//! Only desktop interaction events are accepted, never arbitrary payloads.
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Command {
    Ping,
    Call { id: String, watch: bool },
    Accept { sid: String },
    End { sid: String },
    Input { sid: String, event: Input },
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
