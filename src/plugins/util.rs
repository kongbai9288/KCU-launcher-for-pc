//! 102: shared small helpers for the plugin runtime.
//! Keep this module free of display text: strings here are ASCII codes only.
use serde_json::{json, Value};

pub const MAX_ID_BYTES: usize = 128;
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
pub const MAX_ENTRIES: usize = 256;
pub const HOST_SENDER: &str = "host";
pub const CLI_SENDER: &str = "cli";

pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_BYTES
        && s.is_ascii()
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        && !s.contains("..")
}

pub fn valid_locale(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 16
        && s.is_ascii()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn payload_size(v: &Value) -> usize {
    serde_json::to_string(v).map(|s| s.len()).unwrap_or(usize::MAX)
}

/// Namespaces a plugin may never write into. Host and model slots are
/// registered by the host itself; the two core families are security-only.
pub fn is_withheld(id: &str) -> bool {
    id.starts_with("core.locked.")
        || id.starts_with("core.secure.")
        || id.starts_with("host.")
        || id.starts_with("model.")
}

pub fn audit_line(op: &str, from: &str, to: &str, result: &str) -> Value {
    json!({
        "op": op,
        "from": from,
        "to": to,
        "result": result,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_reject_control_whitespace_and_dotdot() {
        assert!(valid_id("plugin.alpha"));
        assert!(!valid_id(""));
        assert!(!valid_id("a b"));
        assert!(!valid_id("a..b"));
        assert!(!valid_id("a\tb"));
        assert!(!valid_id(&"x".repeat(MAX_ID_BYTES + 1)));
    }

    #[test]
    fn locales_are_ascii_slugs() {
        assert!(valid_locale("zh-CN"));
        assert!(valid_locale("en_US"));
        assert!(!valid_locale("中文"));
        assert!(!valid_locale("has space"));
    }

    #[test]
    fn withheld_namespaces() {
        assert!(is_withheld("core.locked.settings"));
        assert!(is_withheld("core.secure.credentials"));
        assert!(is_withheld("host.uuid.v5"));
        assert!(is_withheld("model.translate"));
        assert!(!is_withheld("plugin.alpha.tool"));
    }

    #[test]
    fn audit_line_has_codes_only() {
        let v = audit_line("send", "a", "b", "delivered");
        assert_eq!(v["op"], "send");
        assert_eq!(v["result"], "delivered");
        assert!(v.get("payload").is_none());
    }
}
