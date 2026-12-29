//! Typed desktop control messages. No commands, paths or arbitrary arguments.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CatalogItem {
    id: String,
    name: String,
    icon: String,
}

pub(super) fn key(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn valid_icon(icon: &str) -> bool {
    use base64::{engine::general_purpose::STANDARD, Engine};
    if icon.is_empty() {
        return true;
    }
    if icon.len() > 8192 {
        return false;
    }
    let Ok(bytes) = STANDARD.decode(icon) else {
        return false;
    };
    let decoder =
        png::Decoder::new_with_limits(bytes.as_slice(), png::Limits { bytes: 512 * 1024 });
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let info = reader.info();
    if info.width > 128 || info.height > 128 || info.animation_control.is_some() {
        return false;
    }
    let mut image = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut image).is_ok() && reader.finish().is_ok()
}

pub(super) fn valid_catalog(apps: &[CatalogItem]) -> bool {
    let mut seen = std::collections::HashSet::new();
    apps.len() <= 48
        && apps.iter().all(|item| {
            key(&item.id)
                && seen.insert(&item.id)
                && !item.name.trim().is_empty()
                && item.name.chars().count() <= 64
                && !item.name.chars().any(|c| {
                    c.is_control()
                        || matches!(c,'/'|'\\'|':'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
                && valid_icon(&item.icon)
        })
}

pub(super) fn parse(text: &str, limit: usize) -> Option<Command> {
    let command: Command = serde_json::from_str(text).ok()?;
    (text.len() <= limit || matches!(command, Command::CatalogResult { .. })).then_some(command)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Power {
    Restart,
    Shutdown,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Command {
    Ping,
    Call {
        id: String,
        watch: bool,
        #[serde(default)]
        display: bool,
    },
    Authorizing {
        sid: String,
    },
    Accept {
        sid: String,
    },
    End {
        sid: String,
    },
    Input {
        sid: String,
        event: Input,
    },
    Text {
        sid: String,
        text: String,
    },
    Profile {
        sid: String,
        height: u16,
        quality: u8,
        fps: u8,
        auto: bool,
        #[serde(default, skip_serializing_if = "automatic_bandwidth")]
        mbps: u16,
    },
    AvcRefresh {
        sid: String,
    },
    AvcStop {
        sid: String,
    },
    Feedback {
        sid: String,
        kbps: u32,
        received: u16,
        decoded: u16,
        decode_ms: u16,
    },
    FrameAck {
        sid: String,
        base: std::num::NonZeroU32,
    },
    Probe {
        sid: String,
        seq: u32,
    },
    Echo {
        sid: String,
        seq: u32,
    },
    Lan {
        sid: String,
        cert: String,
        addrs: Vec<String>,
    },
    MobileLan {
        sid: String,
        cert: String,
        addrs: Vec<String>,
        nonce: String,
    },
    MobileConnected {
        sid: String,
    },
    Relay {
        sid: String,
    },
    App {
        sid: String,
        app: String,
    },
    AppResult {
        sid: String,
        app: String,
        ok: bool,
    },
    CatalogRequest {
        peer: String,
        rid: String,
    },
    CatalogResult {
        rid: String,
        apps: Vec<CatalogItem>,
    },
    CatalogError {
        rid: String,
    },
    CatalogCancel {
        rid: String,
    },
    FileOffer {
        id: String,
        name: String,
        size: u64,
        sha256: String,
    },
    FileAccept {
        sid: String,
    },
    FileAck {
        sid: String,
        offset: u64,
    },
    FileEnd {
        sid: String,
    },
    PowerRequest {
        id: String,
        action: Power,
    },
    PowerResult {
        sid: String,
        ok: bool,
    },
    PowerEnd {
        sid: String,
    },
}

fn automatic_bandwidth(mbps: &u16) -> bool {
    *mbps == 0
}

// Each level includes every lower level. The minimum of two advertised
// levels is the only format supported by both ends.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum VideoMode {
    #[default]
    Full,
    Regions,
    Atlas,
}

// The sender reports the base ID in JPEG APP15. The relay never decodes
// the JPEG. Each update only references the last acknowledged full image.
pub(super) enum Video {
    Avc {
        key: bool,
    },
    Full,
    Patch {
        mode: VideoMode,
        base: std::num::NonZeroU32,
    },
}

impl Video {
    pub(super) fn parse(payload: &[u8]) -> Option<Self> {
        fn jpeg(bytes: &[u8]) -> bool {
            bytes.starts_with(&[0xff, 0xd8]) && bytes.ends_with(&[0xff, 0xd9])
        }
        fn word(data: &[u8], i: usize) -> u32 {
            u16::from_be_bytes([data[i], data[i + 1]]).into()
        }
        fn rect(data: &[u8]) -> Option<(u32, u32)> {
            let (x, y, w, h) = (word(data, 0), word(data, 2), word(data, 4), word(data, 6));
            (w > 0 && h > 0 && x + w <= 3840 && y + h <= 2160).then_some((w, h))
        }
        if jpeg(payload) {
            return Some(Self::Full);
        }
        let (prefix, body) = payload.split_at_checked(8)?;
        let base = std::num::NonZeroU32::new(u32::from_be_bytes(prefix[4..].try_into().ok()?))?;
        let (mode, image) = match &prefix[..4] {
            b"LPH1" => {
                // The nonzero sequence occupies the same four bytes as a patch's
                // base. Bound the envelope here, decode and validate at the viewer.
                let (header, data) = body.split_at_checked(9)?;
                let (w, h) = (word(header, 1), word(header, 3));
                let valid = |n| (64..=4096).contains(&n) && n % 2 == 0;
                let annex_b = data
                    .strip_prefix(&[0, 0, 1][..])
                    .or_else(|| data.strip_prefix(&[0, 0, 0, 1][..]))?;
                return (header[0] <= 1
                    && valid(w)
                    && valid(h)
                    && w * h <= 3840 * 2160
                    && word(header, 5) != 0
                    && word(header, 7) != 0
                    && !annex_b.is_empty())
                .then_some(Self::Avc {
                    key: header[0] == 1,
                });
            }
            b"LPR1" => {
                let (header, image) = body.split_at_checked(8)?;
                rect(header)?;
                (VideoMode::Regions, image)
            }
            b"LPA1" | b"LPS1" => {
                // A scroll update first reuses an unchanged block from the
                // acknowledged image, then applies at least one JPEG tile.
                let (min_count, body) = if &prefix[..4] == b"LPS1" {
                    let (copy, rest) = body.split_at_checked(12)?;
                    let (w, h) = rect(copy)?;
                    let (sx, sy) = (word(copy, 8), word(copy, 10));
                    if sx != word(copy, 0) || sy == word(copy, 2) || sx + w > 3840 || sy + h > 2160
                    {
                        return None;
                    }
                    (1, rest)
                } else {
                    (2, body)
                };
                let (header, body) = body.split_at_checked(5)?;
                let (width, height, count) =
                    (word(header, 0), word(header, 2), usize::from(header[4]));
                if !(1..=3840).contains(&width)
                    || !(1..=2160).contains(&height)
                    || !(min_count..=32).contains(&count)
                {
                    return None;
                }
                let (entries, image) = body.split_at_checked(count * 12)?;
                let mut remaining = width * height;
                for entry in entries.chunks_exact(12) {
                    let (w, h) = rect(entry)?;
                    if word(entry, 8) + w > width || word(entry, 10) + h > height {
                        return None;
                    }
                    remaining = remaining.checked_sub(w * h)?;
                }
                (VideoMode::Atlas, image)
            }
            _ => return None,
        };
        jpeg(image).then_some(Self::Patch { mode, base })
    }
}

// Mirror the desktop address filter. This only validates the envelope:
// actual overlay interface and route selection belong to the endpoints.
// https://tailscale.com/docs/reference/reserved-ip-addresses
fn tailnet_address(ip: &std::net::Ipv4Addr) -> bool {
    let addr = ip.octets();
    matches!(addr, [100, 64..=127, _, _])
        && !matches!(
            addr,
            [100, 64, 0, 0]
                | [100, 127, 255, 255]
                | [100, 100, 0 | 100, _]
                | [100, 115, 92 | 93, _]
                | [100, 101, 102, 103]
        )
}

// Validate the narrow signalling envelope only. The two applications
// authenticate each other's TLS certificates directly.
pub(super) fn valid_candidate(cert: &str, addrs: &[String], tailnet: bool) -> bool {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::net::SocketAddrV4;

    (1..=4).contains(&addrs.len())
        && !cert.is_empty()
        && cert.len() <= 900
        && STANDARD.decode(cert).is_ok()
        && addrs.iter().enumerate().all(|(i, addr)| {
            !addrs[..i].contains(addr)
                && addr.parse::<SocketAddrV4>().is_ok_and(|socket| {
                    (socket.ip().is_private() || tailnet && tailnet_address(socket.ip()))
                        && socket.port() >= 1024
                        && socket.to_string() == *addr
                })
        })
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Input {
    Move {
        x: u16,
        y: u16,
    },
    Button {
        x: u16,
        y: u16,
        button: u8,
        down: bool,
    },
    Scroll {
        x: u16,
        y: u16,
        delta: i16,
    },
    Key {
        key: String,
        down: bool,
    },
    Release,
}

impl Input {
    pub fn valid(&self) -> bool {
        match self {
            Input::Move { .. } | Input::Release => true,
            Input::Button { button, .. } => *button <= 2,
            Input::Scroll { delta, .. } => (1..=10).contains(&delta.unsigned_abs()),
            Input::Key { key, .. } => {
                matches!(key.as_bytes(), [b] if b.is_ascii_graphic() && !b.is_ascii_uppercase())
                    || matches!(
                        key.as_str(),
                        "enter"
                            | "space"
                            | "backspace"
                            | "tab"
                            | "escape"
                            | "delete"
                            | "insert"
                            | "home"
                            | "end"
                            | "pageup"
                            | "pagedown"
                            | "up"
                            | "down"
                            | "left"
                            | "right"
                            | "shift"
                            | "control"
                            | "alt"
                            | "meta"
                            | "f1"
                            | "f2"
                            | "f3"
                            | "f4"
                            | "f5"
                            | "f6"
                            | "f7"
                            | "f8"
                            | "f9"
                            | "f10"
                            | "f11"
                            | "f12"
                    )
            }
        }
    }
}
