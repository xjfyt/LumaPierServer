//! Typed desktop control messages. No commands, paths or arbitrary arguments.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum App {
    Calculator,
    Notes,
    Files,
    Monitor,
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
    Profile {
        sid: String,
        height: u16,
        quality: u8,
        fps: u8,
        auto: bool,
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
    Relay {
        sid: String,
    },
    App {
        sid: String,
        app: App,
    },
    AppResult {
        sid: String,
        app: App,
        ok: bool,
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

// Validate the narrow signalling envelope only. The two applications
// authenticate each other's TLS certificates directly.
pub(super) fn valid_candidate(cert: &str, addrs: &[String]) -> bool {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::net::SocketAddrV4;

    (1..=4).contains(&addrs.len())
        && !cert.is_empty()
        && cert.len() <= 900
        && STANDARD.decode(cert).is_ok()
        && addrs.iter().enumerate().all(|(i, addr)| {
            !addrs[..i].contains(addr)
                && addr.parse::<SocketAddrV4>().is_ok_and(|socket| {
                    socket.ip().is_private() && socket.port() >= 1024 && socket.to_string() == *addr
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
