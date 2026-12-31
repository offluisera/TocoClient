//! Minecraft 1.8.9 JSON chat component parser, plain-text renderer, and safe URL validator.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ProtocolError;

/// Hard size bound on incoming JSON chat strings (256 KiB).
pub const MAX_CHAT_JSON_BYTES: usize = 256 * 1024;
/// Hard recursion depth bound for nested chat components.
pub const MAX_CHAT_DEPTH: usize = 32;

/// Click event attached to a chat span (section 5.3: only `http://` / `https://` URLs are allowed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatClickEvent {
    pub action: String,
    pub value: String,
}

/// Structured Minecraft 1.8.9 chat component.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatComponent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translate: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<ChatComponent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underlined: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obfuscated: Option<bool>,
    #[serde(
        default,
        rename = "clickEvent",
        skip_serializing_if = "Option::is_none"
    )]
    pub click_event: Option<ChatClickEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<ChatComponent>,
}

impl ChatComponent {
    /// Creates a simple plain-text component.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    /// Safely parses any valid Minecraft 1.8.9 chat JSON value (string, array, or object).
    pub fn from_json_str(raw: &str) -> Result<Self, ProtocolError> {
        if raw.len() > MAX_CHAT_JSON_BYTES {
            return Err(ProtocolError::LengthExceedsLimit {
                actual: raw.len(),
                limit: MAX_CHAT_JSON_BYTES,
            });
        }
        let value: Value =
            serde_json::from_str(raw).map_err(|err| ProtocolError::InvalidJson(err.to_string()))?;
        Self::from_json_value(&value, 0)
    }

    /// Parses a [`serde_json::Value`] with strict recursion depth limits.
    pub fn from_json_value(value: &Value, depth: usize) -> Result<Self, ProtocolError> {
        if depth > MAX_CHAT_DEPTH {
            return Err(ProtocolError::ChatDepthExceeded);
        }

        match value {
            Value::String(s) => Ok(Self::plain(s.clone())),
            Value::Bool(b) => Ok(Self::plain(b.to_string())),
            Value::Number(n) => Ok(Self::plain(n.to_string())),
            Value::Null => Ok(Self::default()),
            Value::Array(arr) => {
                let mut root = Self::default();
                for item in arr.iter().take(1024) {
                    root.extra.push(Self::from_json_value(item, depth + 1)?);
                }
                Ok(root)
            }
            Value::Object(obj) => {
                let mut comp = Self {
                    text: obj.get("text").and_then(Value::as_str).map(str::to_string),
                    translate: obj
                        .get("translate")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    color: obj.get("color").and_then(Value::as_str).map(str::to_string),
                    bold: obj.get("bold").and_then(Value::as_bool),
                    italic: obj.get("italic").and_then(Value::as_bool),
                    underlined: obj.get("underlined").and_then(Value::as_bool),
                    strikethrough: obj.get("strikethrough").and_then(Value::as_bool),
                    obfuscated: obj.get("obfuscated").and_then(Value::as_bool),
                    click_event: obj.get("clickEvent").and_then(|ce| {
                        let action = ce.get("action")?.as_str()?.to_string();
                        let value = ce.get("value")?.as_str()?.to_string();
                        Some(ChatClickEvent { action, value })
                    }),
                    ..Self::default()
                };

                if let Some(Value::Array(with_arr)) = obj.get("with") {
                    for item in with_arr.iter().take(64) {
                        comp.with.push(Self::from_json_value(item, depth + 1)?);
                    }
                }
                if let Some(Value::Array(extra_arr)) = obj.get("extra") {
                    for item in extra_arr.iter().take(1024) {
                        comp.extra.push(Self::from_json_value(item, depth + 1)?);
                    }
                }
                Ok(comp)
            }
        }
    }

    /// Serializes this component to compact Minecraft chat JSON.
    pub fn to_json_string(&self) -> Result<String, ProtocolError> {
        serde_json::to_string(self).map_err(|err| ProtocolError::InvalidJson(err.to_string()))
    }

    /// Flattens this component tree into plain readable text with legacy `§` codes stripped.
    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        self.write_plain(&mut out, 0);
        strip_legacy_formatting(&out)
    }

    /// Returns a validated clickable URL only if `clickEvent` is `open_url` with `http://` or `https://`.
    pub fn safe_open_url(&self) -> Option<&str> {
        let ce = self.click_event.as_ref()?;
        if ce.action == "open_url" && is_safe_chat_url(&ce.value) {
            Some(ce.value.as_str())
        } else {
            None
        }
    }

    fn write_plain(&self, out: &mut String, depth: usize) {
        if depth > MAX_CHAT_DEPTH {
            return;
        }
        if let Some(text) = &self.text {
            out.push_str(text);
        } else if let Some(key) = &self.translate {
            out.push_str(key);
            if !self.with.is_empty() {
                out.push('(');
                for (i, arg) in self.with.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    arg.write_plain(out, depth + 1);
                }
                out.push(')');
            }
        }
        for child in &self.extra {
            child.write_plain(out, depth + 1);
        }
    }
}

/// Validates chat links per section 5.3: strictly `http://` or `https://` only.
pub fn is_safe_chat_url(url: &str) -> bool {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !trimmed.chars().any(char::is_control)
        && trimmed.len() <= 2048
}

/// Strips legacy Minecraft `§<code_char>` formatting sequences from strings.
pub fn strip_legacy_formatting(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            let _ = chars.next();
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chat_json_and_strips_legacy_codes() {
        let raw = r#"{"text":"§6Toco ","bold":true,"extra":[{"text":"§b1.8.9","clickEvent":{"action":"open_url","value":"https://example.com"}}]}"#;
        let parsed = ChatComponent::from_json_str(raw);
        assert!(parsed.is_ok());
        if let Ok(comp) = parsed {
            assert_eq!(comp.to_plain_text(), "Toco 1.8.9");
            assert_eq!(comp.extra[0].safe_open_url(), Some("https://example.com"));
        }
    }

    #[test]
    fn rejects_non_http_chat_urls() {
        assert!(is_safe_chat_url("https://minecraft.net"));
        assert!(is_safe_chat_url("http://example.com"));
        assert!(!is_safe_chat_url("file:///C:/Windows/cmd.exe"));
        assert!(!is_safe_chat_url("javascript:alert(1)"));
        assert!(!is_safe_chat_url("ms-msdt:/id"));
    }
}
