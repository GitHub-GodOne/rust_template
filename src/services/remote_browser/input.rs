//! A closed application protocol. No DevTools method or session id comes from the viewer.
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Input {
    Navigate {
        url: String,
    },
    NewTab,
    SelectTab {
        id: String,
    },
    CloseTab {
        id: String,
    },
    Back,
    Forward,
    Reload,
    Stop,
    Viewport {
        width: u32,
        height: u32,
    },
    Pause,
    Resume,
    Text {
        text: String,
    },
    Key {
        key: String,
        code: String,
        which: u16,
        modifiers: u8,
        down: bool,
    },
    Pointer {
        action: Action,
        x: f64,
        y: f64,
        button: Button,
        buttons: u8,
        clicks: u8,
        modifiers: u8,
    },
    Wheel {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        modifiers: u8,
    },
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Down,
    Up,
    Move,
}
#[derive(Deserialize, serde::Serialize, Debug)]
#[serde(rename_all = "lowercase")]
pub(super) enum Button {
    Left,
    Right,
    Middle,
    None,
}

pub(super) fn web_url(value: &str) -> Option<String> {
    if value.len() > 8192 || value.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}

pub(super) fn metrics(width: u32, height: u32) -> Value {
    json!({"width":width.clamp(320,1920),"height":height.clamp(200,1200),
        "deviceScaleFactor":1,"mobile":false})
}

impl Input {
    pub(super) fn event(self) -> Option<(&'static str, Value)> {
        let x = |n: f64| n.clamp(0., 1919.);
        let y = |n: f64| n.clamp(0., 1199.);
        match self {
            Self::Text { text } if text.len() <= 32768 => {
                Some(("Input.insertText", json!({"text":text})))
            }
            Self::Key {
                key,
                code,
                which,
                modifiers,
                down,
            } if key.len() <= 32 && code.len() <= 32 && which <= 255 => {
                let enter = key == "Enter" && down;
                let kind = if enter {
                    "keyDown"
                } else if down {
                    "rawKeyDown"
                } else {
                    "keyUp"
                };
                Some((
                    "Input.dispatchKeyEvent",
                    json!({"type":kind,"key":key,"code":code,
                  "windowsVirtualKeyCode":which,"text":if enter{"\r"}else{""},"modifiers":modifiers&15}),
                ))
            }
            Self::Pointer {
                action,
                x: px,
                y: py,
                button,
                buttons,
                clicks,
                modifiers,
            } => {
                let kind = match action {
                    Action::Down => "mousePressed",
                    Action::Up => "mouseReleased",
                    Action::Move => "mouseMoved",
                };
                Some((
                    "Input.dispatchMouseEvent",
                    json!({"type":kind,"x":x(px),"y":y(py),"button":button,
                    "buttons":buttons&7,"clickCount":clicks.min(3),"modifiers":modifiers&15}),
                ))
            }
            Self::Wheel {
                x: px,
                y: py,
                dx,
                dy,
                modifiers,
            } => Some((
                "Input.dispatchMouseEvent",
                json!({
                "type":"mouseWheel","x":x(px),"y":y(py),"deltaX":dx.clamp(-4000.,4000.),"deltaY":dy.clamp(-4000.,4000.),"modifiers":modifiers&15}),
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_is_http_only() {
        assert_eq!(
            web_url("https://example.org").as_deref(),
            Some("https://example.org/")
        );
        for url in [
            "file:///etc/example",
            "data:text/plain,example",
            "about:blank",
            "javascript:1",
            "chrome://settings",
            "https://name:pass@example.org",
            "example.org",
            "http://ex\nample.org",
        ] {
            assert!(web_url(url).is_none(), "{url}");
        }
    }
    #[test]
    fn input_is_bounded_and_does_not_forward_raw_commands() {
        assert!(serde_json::from_value::<Input>(
            json!({"type":"text","text":"x","method":"other"})
        )
        .is_err());
        assert!(serde_json::from_value::<Input>(json!({"type":"raw","method":"other"})).is_err());
        assert_eq!(metrics(5000, 10)["width"], 1920);
        assert_eq!(metrics(5000, 10)["height"], 200);
        let cmd = Input::Text {
            text: "输入中文🙂".to_owned(),
        }
        .event()
        .unwrap();
        assert_eq!(cmd.0, "Input.insertText");
        assert_eq!(cmd.1["text"], "输入中文🙂");
    }
}
