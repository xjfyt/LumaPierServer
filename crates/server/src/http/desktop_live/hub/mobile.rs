//! Per-socket mobile roles are selected before joining, never promoted by
//! commands. Each invitation negotiates its own path and content scope.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

impl MobileCaps {
    #[cfg(test)]
    pub(super) const NONE: Self = Self {
        control: false,
        android_host: false,
        display: false,
        lan: false,
    };

    pub(in crate::http::desktop_live) fn valid_for(self, role: Role, v2: bool) -> bool {
        (!role.mobile() || v2)
            && (!self.android_host || (role == Role::Android && !self.control && !self.display))
    }

    pub(super) fn advertise(self, ready: &mut Value, role: Role) {
        if role == Role::OtherDesktop {
            return;
        }
        if self.control {
            ready["mobile_control"] = json!(true);
        }
        if self.display {
            ready["display"] = json!(true);
        }
        if self.lan {
            ready["mobile_lan"] = json!(true);
        }
    }

    pub(super) fn allows(self, cmd: &Command) -> bool {
        match cmd {
            Command::Ping | Command::End { .. } | Command::Relay { .. } => true,
            Command::MobileConnected { .. } => self.lan,
            Command::Authorizing { .. } | Command::Accept { .. } | Command::Echo { .. } => {
                self.android_host
            }
            Command::Call { .. } | Command::Profile { .. } => !self.android_host,
            Command::Input { .. } | Command::Text { .. } => self.control && !self.android_host,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Path {
    Relay,
    AwaitingOffer,
    Connecting,
    Direct,
    Fallback,
}

#[derive(Clone, Copy)]
pub(super) enum Channel {
    Desktop,
    Mobile {
        android_host: bool,
        display: bool,
        // An old viewer must still receive the original watch response.
        mark_viewer: bool,
        mark_host: bool,
        path: Path,
    },
}

// Dequeue rechecks both the grant and the path on which a message was queued.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::http::desktop_live) enum Guard {
    Always,
    Authorizing,
    BeforeDirect,
    Candidate,
    Connected,
    AfterDirect,
}

impl Channel {
    pub(super) fn negotiate(
        viewer: Role,
        caps: MobileCaps,
        host: &Peer,
        same_v2: bool,
        watch: bool,
        display: bool,
    ) -> Option<Self> {
        if !viewer.mobile() && !host.role.mobile() {
            return (!display).then_some(Self::Desktop);
        }
        if !same_v2 || caps.android_host {
            return None;
        }
        let other = host.extensions.mobile;
        let lan = caps.lan && other.lan;
        let android_host = other.android_host;
        let control = caps.control && other.control;
        if android_host {
            if viewer != Role::Windows || host.role != Role::Android || !caps.control || display {
                return None;
            }
        } else if !viewer.mobile()
            || host.role != Role::Windows
            || (!watch && !control)
            || (display && !(watch && caps.display && other.display))
        {
            return None;
        }
        // Even if only one Windows extension survives an older proxy,
        // identify a mobile caller so the desktop still asks for consent.
        let mark_host = android_host || other.control || other.display || other.lan;
        let mark_viewer = mark_host && (caps.control || caps.display || caps.lan);
        Some(Self::Mobile {
            android_host,
            display,
            mark_viewer,
            mark_host,
            path: if lan {
                Path::AwaitingOffer
            } else {
                Path::Relay
            },
        })
    }

    pub(super) fn mobile(self) -> bool {
        matches!(self, Self::Mobile { .. })
    }

    // Desktop viewers keep the desktop profile range. A phone may request a
    // larger picture only while its read-only second display is on the LAN.
    pub(super) fn profile_guard(self, cmd: &Command) -> Option<Guard> {
        let Self::Mobile {
            android_host: false,
            display,
            path,
            ..
        } = self
        else {
            return Some(Guard::Always);
        };
        match cmd {
            Command::Profile {
                height: 540 | 720,
                fps: 5..=30,
                mbps: 0,
                ..
            } => Some(Guard::Always),
            Command::Profile {
                height: 900 | 1080,
                fps: 5..=20,
                mbps: 0,
                ..
            } if display && path == Path::Direct => Some(Guard::Connected),
            Command::Profile { .. } => None,
            _ => Some(Guard::Always),
        }
    }

    pub(super) fn describe(self, msg: &mut Value, viewer: bool) {
        if let Self::Mobile {
            mark_viewer,
            mark_host,
            display,
            path,
            ..
        } = self
        {
            if (viewer && mark_viewer) || (!viewer && mark_host) {
                msg["mobile"] = json!(true);
            }
            if display {
                msg["display"] = json!(true);
            }
            if path == Path::AwaitingOffer {
                msg["mobile_lan"] = json!(true);
            }
        }
    }

    pub(super) fn relay_notice<'a>(self, viewer: &'a str, host: &'a str) -> Option<&'a str> {
        match self {
            Self::Mobile {
                android_host,
                path: Path::Relay,
                ..
            } => Some(if android_host { viewer } else { host }),
            _ => None,
        }
    }

    pub(super) fn relay_guard(self) -> Option<Guard> {
        match self {
            Self::Mobile {
                path: Path::Direct, ..
            } => None,
            Self::Mobile {
                path: Path::Fallback,
                ..
            } => Some(Guard::AfterDirect),
            Self::Mobile { .. } => Some(Guard::BeforeDirect),
            Self::Desktop => Some(Guard::Always),
        }
    }

    pub(super) fn current(self, guard: Guard) -> bool {
        match guard {
            Guard::Always => true,
            Guard::Candidate => matches!(
                self,
                Self::Mobile {
                    path: Path::Connecting,
                    ..
                }
            ),
            Guard::Connected => matches!(
                self,
                Self::Mobile {
                    path: Path::Direct,
                    ..
                }
            ),
            _ => self.relay_guard() == Some(guard),
        }
    }
}

impl Hub {
    // tick() already expired late offers. Only the invited Android socket
    // can switch once to the OS dialog timer. Legacy hosts accept directly.
    pub(super) fn android_authorizing(&mut self, link: &Link, sid: String) {
        let Some(pair) = self.pairs.get_mut(&sid) else {
            return;
        };
        if !link.mobile.android_host
            || pair.host != link.id
            || !matches!(pair.consent, Consent::Offered(_))
        {
            return;
        }
        if !self.peers.get(&pair.viewer).is_some_and(Peer::available) {
            self.end(&sid, "closed");
            return;
        }
        pair.consent = Consent::Authorizing(Instant::now());
        self.send_guarded(
            &link.id,
            json!({"type":"authorizing","sid":sid}).to_string(),
            Some(sid),
            Guard::Authorizing,
        );
    }

    // Called after authenticating both peers and checking an accepted SID.
    pub(super) fn mobile_signal(&mut self, sid: &str, viewer: bool, to: &str, cmd: &Command) {
        let Some(pair) = self.pairs.get_mut(sid) else {
            return;
        };
        let Channel::Mobile {
            android_host, path, ..
        } = &mut pair.channel
        else {
            return;
        };
        let from_windows = viewer == *android_host;
        let guard = match cmd {
            Command::MobileLan {
                cert, addrs, nonce, ..
            } if from_windows
                && *path == Path::AwaitingOffer
                && valid_candidate(cert, addrs, false)
                && STANDARD.decode(nonce).is_ok_and(|bytes| bytes.len() == 32) =>
            {
                *path = Path::Connecting;
                Guard::Candidate
            }
            Command::MobileConnected { .. } if !from_windows && *path == Path::Connecting => {
                *path = Path::Direct;
                pair.frames.clear();
                pair.notices = 0;
                Guard::Connected
            }
            Command::Relay { .. } => {
                *path = match *path {
                    Path::Direct => Path::Fallback,
                    Path::Connecting | Path::AwaitingOffer => Path::Relay,
                    _ => return,
                };
                Guard::Always
            }
            // Committed text stays on WSS, including during direct video.
            Command::Text { text, .. }
                if !*android_host
                    && viewer
                    && !pair.watch
                    && (1..=256).contains(&text.len())
                    && !text.chars().any(|c| {
                        c.is_control()
                            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                    })
                    && pair.stream.as_mut().is_some_and(|s| s.text.allow(8)) =>
            {
                Guard::Always
            }
            _ => return,
        };
        if let Ok(text) = serde_json::to_string(cmd) {
            self.send_guarded(to, text, Some(sid.to_owned()), guard);
        }
    }
}
