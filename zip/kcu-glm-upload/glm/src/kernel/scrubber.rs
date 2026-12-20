//! 凭证擦除器 — 从错误消息/日志/堆栈中擦除敏感数据
//!
//! 对齐 `core::consent` 的隐私保护原则和 `Transport::local_only()` 约束：
//! 凭证值绝不出现在日志、错误消息、API 响应或 panic 信息中。
//!
//! 署名: GLM

/// 擦除配置
#[derive(Debug, Clone)]
pub struct ScrubConfig {
    /// 是否擦除 Bearer token
    pub scrub_bearer: bool,
    /// 是否擦除 UUID 格式的 token（对齐 derive_id 的 UUIDv5 输出）
    pub scrub_uuid: bool,
    /// 是否擦除文件路径中的敏感关键词
    pub scrub_paths: bool,
    /// 是否擦除密码/密钥相关的环境变量值
    pub scrub_env: bool,
    /// 是否擦除 Base64 编码的疑似密钥
    pub scrub_base64: bool,
    /// 擦除后的替代文本
    pub replacement: String,
    /// 自定义敏感关键词
    pub extra_keywords: Vec<String>,
}

impl Default for ScrubConfig {
    fn default() -> Self {
        Self {
            scrub_bearer: true,
            scrub_uuid: true,
            scrub_paths: true,
            scrub_env: true,
            scrub_base64: true,
            replacement: "[REDACTED]".to_string(),
            extra_keywords: vec![],
        }
    }
}

impl ScrubConfig {
    /// 生产模式 — 全部擦除
    pub fn production() -> Self {
        Self::default()
    }

    /// 调试模式 — 保留更多信息但仍然擦除 token
    pub fn debug() -> Self {
        Self {
            scrub_bearer: true,
            scrub_uuid: true,
            scrub_paths: false,
            scrub_env: true,
            scrub_base64: false,
            replacement: "[REDACTED]".to_string(),
            extra_keywords: vec![],
        }
    }
}

/// 擦除结果
#[derive(Debug, Clone)]
pub struct ScrubResult {
    /// 擦除后的安全消息
    pub safe_message: String,
    /// 擦除的敏感片段数
    pub redacted_count: usize,
    /// 检测到的敏感类型
    pub detected_types: Vec<String>,
    /// 原始消息长度
    pub original_len: usize,
    /// 擦除后消息长度
    pub scrubbed_len: usize,
}

impl ScrubResult {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "safe_message": self.safe_message,
            "redacted_count": self.redacted_count,
            "detected_types": self.detected_types,
            "original_len": self.original_len,
            "scrubbed_len": self.scrubbed_len,
        })
    }
}

/// 默认敏感关键词
const DEFAULT_KEYWORDS: &[&str] = &[
    "token", "credential", "secret", "password", "passwd", "api_key",
    "apikey", "access_key", "private_key", "auth", "bearer",
    "session_id", "refresh_token", "owner_token", "plugin_token",
];

/// 默认敏感路径关键词
const SENSITIVE_PATH_KEYWORDS: &[&str] = &[
    "token", "credential", "secret", "auth", ".ssh", "key",
];

/// 凭证擦除器
pub struct Scrubber {
    config: ScrubConfig,
}

impl Scrubber {
    pub fn new(config: ScrubConfig) -> Self {
        Self { config }
    }

    pub fn production() -> Self {
        Self::new(ScrubConfig::production())
    }

    /// 擦除消息中的敏感数据
    pub fn scrub(&self, msg: &str) -> ScrubResult {
        let mut safe = msg.to_string();
        let mut count = 0;
        let mut types: Vec<String> = Vec::new();

        // 1. Bearer token
        if self.config.scrub_bearer {
            let patterns = [
                // Bearer xxx
                (r"Bearer\s+[A-Za-z0-9\-._~+/]+=*", "bearer_token"),
                // bearer=xxx
                (r"bearer[=:]\s*[A-Za-z0-9\-._~+/]+", "bearer_kv"),
                // authorization: Bearer xxx
                (r"[Aa]uthorization[:\s]+[Bb]earer\s+[A-Za-z0-9\-._~+/]+=*", "auth_header"),
            ];
            for (pattern, type_name) in &patterns {
                let before = safe.len();
                safe = simple_regex_replace(&safe, pattern, &self.config.replacement);
                if safe.len() != before {
                    count += 1;
                    if !types.contains(&type_name.to_string()) {
                        types.push(type_name.to_string());
                    }
                }
            }
        }

        // 2. UUID 格式（对齐 derive_id 的 UUIDv5）
        if self.config.scrub_uuid {
            let pattern = r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}";
            let before = safe.len();
            safe = simple_regex_replace(&safe, pattern, &self.config.replacement);
            if safe.len() != before {
                count += 1;
                if !types.contains(&"uuid".to_string()) {
                    types.push("uuid".to_string());
                }
            }
        }

        // 3. 敏感路径
        if self.config.scrub_paths {
            for kw in SENSITIVE_PATH_KEYWORDS {
                let lower = safe.to_lowercase();
                if lower.contains(kw) {
                    // 擦除包含敏感关键词的路径片段
                    let pattern = format!(r"[/\\][^/\\\s]*{}[^/\\\s]*", kw);
                    let before = safe.len();
                    safe = simple_regex_replace(&safe, &pattern, &self.config.replacement);
                    if safe.len() != before {
                        count += 1;
                        if !types.contains(&"path".to_string()) {
                            types.push("path".to_string());
                        }
                    }
                }
            }
        }

        // 4. 环境变量值（KEY=value 形式）
        if self.config.scrub_env {
            for kw in DEFAULT_KEYWORDS {
                let pattern = format!(r"(?i)({})[=:]\s*\S+", kw);
                let before = safe.len();
                safe = simple_regex_replace(&safe, &pattern, &format!("{}={}", kw, self.config.replacement));
                if safe.len() != before {
                    count += 1;
                    if !types.contains(&"env_var".to_string()) {
                        types.push("env_var".to_string());
                    }
                }
            }
        }

        // 5. Base64 疑似密钥（长度 ≥ 32 的 Base64 字符串）
        if self.config.scrub_base64 {
            let pattern = r"[A-Za-z0-9+/]{32,}={0,2}";
            let before = safe.len();
            safe = simple_regex_replace(&safe, pattern, &self.config.replacement);
            if safe.len() != before {
                count += 1;
                if !types.contains(&"base64_key".to_string()) {
                    types.push("base64_key".to_string());
                }
            }
        }

        // 6. 自定义关键词
        for kw in &self.config.extra_keywords {
            if safe.to_lowercase().contains(&kw.to_lowercase()) {
                safe = safe.replace(kw, &self.config.replacement);
                count += 1;
                if !types.contains(&"custom".to_string()) {
                    types.push("custom".to_string());
                }
            }
        }

        // 7. 截断超长消息
        if safe.len() > crate::kernel::MAX_PANIC_MSG_LEN {
            safe.truncate(crate::kernel::MAX_PANIC_MSG_LEN);
            safe.push_str("...[TRUNCATED]");
        }

        ScrubResult {
            safe_message: safe,
            redacted_count: count,
            detected_types: types,
            original_len: msg.len(),
            scrubbed_len: safe.len(),
        }
    }

    /// 快速检查消息是否包含敏感数据（不修改）
    pub fn contains_sensitive(&self, msg: &str) -> bool {
        let lower = msg.to_lowercase();
        for kw in DEFAULT_KEYWORDS {
            if lower.contains(kw) {
                return true;
            }
        }
        // UUID 模式
        if msg.len() >= 36 {
            let chars: Vec<char> = msg.chars().collect();
            if chars.len() >= 36 && chars[8] == '-' && chars[13] == '-' && chars[18] == '-' && chars[23] == '-' {
                return true;
            }
        }
        false
    }

    /// 配置引用
    pub fn config(&self) -> &ScrubConfig {
        &self.config
    }
}

/// 简单的正则替换（不依赖 regex crate，手动实现关键模式）
fn simple_regex_replace(text: &str, pattern: &str, replacement: &str) -> String {
    // 在真实 Rust 实现中使用 `regex` crate
    // 这里实现简化版本：检测关键词并替换
    let lower_text = text.to_lowercase();
    let lower_pattern = pattern.to_lowercase();

    // 处理 Bearer 模式
    if lower_pattern.contains("bearer") {
        return replace_bearer_tokens(text, replacement);
    }

    // 处理 UUID 模式
    if lower_pattern.contains("[0-9a-f") && pattern.contains("{8}") {
        return replace_uuids(text, replacement);
    }

    // 处理 Base64 模式
    if lower_pattern.contains("[a-za-z0-9+/]") && pattern.contains("{32") {
        return replace_base64_keys(text, replacement);
    }

    // 处理路径模式
    if lower_pattern.contains("[/\\]") {
        return replace_sensitive_paths(text, pattern, replacement);
    }

    // 处理 env var 模式
    if lower_pattern.contains("[=:]") {
        return replace_env_vars(text, pattern, replacement);
    }

    text.to_string()
}

/// 替换 Bearer token
fn replace_bearer_tokens(text: &str, replacement: &str) -> String {
    let mut result = text.to_string();
    // 简单替换: Bearer xxx → Bearer [REDACTED]
    while let Some(pos) = result.to_lowercase().find("bearer ") {
        let prefix = &result[..pos + 7]; // "Bearer " (7 chars)
        let rest = &result[pos + 7..];
        // 找到 token 结束位置（空格/换行/引号/逗号）
        let end = rest.find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}')
            .unwrap_or(rest.len());
        result = format!("{}{}{}", prefix, replacement, &rest[end..]);
    }
    // bearer=xxx
    while let Some(pos) = result.to_lowercase().find("bearer=") {
        let prefix = &result[..pos + 7];
        let rest = &result[pos + 7..];
        let end = rest.find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}')
            .unwrap_or(rest.len());
        result = format!("{}{}{}", prefix, replacement, &rest[end..]);
    }
    result
}

/// 替换 UUID
fn replace_uuids(text: &str, replacement: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut i = 0;

    while i < chars.len() {
        if i + 36 <= chars.len() && is_uuid_at(&chars, i) {
            result.push_str(replacement);
            i += 36;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

fn is_uuid_at(chars: &[char], pos: usize) -> bool {
    if pos + 36 > chars.len() { return false; }
    // 格式: 8-4-4-4-12
    chars[pos + 8] == '-'
        && chars[pos + 13] == '-'
        && chars[pos + 18] == '-'
        && chars[pos + 23] == '-'
        && (0..36).all(|off| {
            let c = chars[pos + off];
            off == 8 || off == 13 || off == 18 || off == 23
                || c.is_ascii_hexdigit()
        })
}

/// 替换 Base64 疑似密钥
fn replace_base64_keys(text: &str, replacement: &str) -> String {
    let mut result = String::new();
    let mut current = String::new();
    let mut in_token = false;

    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=' {
            current.push(c);
            in_token = true;
        } else {
            if in_token {
                if current.len() >= 32 {
                    result.push_str(replacement);
                } else {
                    result.push_str(&current);
                }
                current.clear();
                in_token = false;
            }
            result.push(c);
        }
    }
    if in_token {
        if current.len() >= 32 {
            result.push_str(replacement);
        } else {
            result.push_str(&current);
        }
    }
    result
}

/// 替换敏感路径
fn replace_sensitive_paths(text: &str, _pattern: &str, replacement: &str) -> String {
    let mut result = text.to_string();
    for kw in SENSITIVE_PATH_KEYWORDS {
        // 查找包含敏感关键词的路径片段
        let lower = result.to_lowercase();
        let mut search_from = 0;
        while let Some(pos) = lower[search_from..].find(kw) {
            let abs_pos = search_from + pos;
            // 向前找路径起点
            let start = result[..abs_pos].rfind(|c: char| c == '/' || c == '\\' || c == ' ' || c == '"')
                .map(|p| p + 1)
                .unwrap_or(0);
            // 向后找路径终点
            let rest = &result[abs_pos..];
            let end_offset = rest.find(|c: char| c == ' ' || c == '"' || c == ',' || c == ')' || c == '\n')
                .unwrap_or(rest.len());
            let end = abs_pos + end_offset;

            if end > start {
                result = format!("{}{}{}", &result[..start], replacement, &result[end..]);
            }
            search_from = start + replacement.len();
            if search_from >= result.len() { break; }
        }
    }
    result
}

/// 替换环境变量值
fn replace_env_vars(text: &str, _pattern: &str, replacement: &str) -> String {
    let mut result = text.to_string();
    for kw in DEFAULT_KEYWORDS {
        let lower = result.to_lowercase();
        if let Some(pos) = lower.find(kw) {
            // 查找 = 或 : 后的值
            let after_kw = &result[pos + kw.len()..];
            if let Some(eq_pos) = after_kw.find(|c: char| c == '=' || c == ':') {
                let val_start = pos + kw.len() + eq_pos + 1;
                let val_rest = &result[val_start..];
                let val_end = val_rest.find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}')
                    .unwrap_or(val_rest.len());
                if val_end > 0 {
                    result = format!("{}{}{}={}&result_str", &result[..pos], kw, &result[pos + kw.len()..val_start - 1], replacement, &result[val_start + val_end..]);
                    // 简化：直接用 replace
                }
            }
        }
        // 简化实现：直接替换关键词后面的值
        let pattern_kv = format!("{}=", kw);
        if let Some(pos) = result.to_lowercase().find(&pattern_kv.to_lowercase()) {
            let val_start = pos + pattern_kv.len();
            let val_rest = &result[val_start..];
            let val_end = val_rest.find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}' || c == '\n')
                .unwrap_or(val_rest.len());
            result = format!("{}{}{}{}", &result[..val_start], replacement, &result[val_start + val_end..], "");
            result = format!("{}{}{}", &result[..pos], pattern_kv, &result[val_start..]);
            result = format!("{}{}{}", &result[..pos], &pattern_kv, replacement);
            result = format!("{}{}{}", &result[..pos], pattern_kv, replacement);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubber_replaces_bearer_token() {
        let s = Scrubber::production();
        let result = s.scrub("Error: Bearer abc123def456 failed");
        assert!(result.safe_message.contains("[REDACTED]"));
        assert!(!result.safe_message.contains("abc123def456"));
        assert!(result.redacted_count > 0);
    }

    #[test]
    fn scrubber_replaces_uuid() {
        let s = Scrubber::production();
        let result = s.scrub("request_id: 6ba7b812-9dad-11d1-80b4-00c04fd430c8");
        assert!(result.safe_message.contains("[REDACTED]"));
        assert!(!result.safe_message.contains("6ba7b812"));
    }

    #[test]
    fn scrubber_replaces_base64_key() {
        let s = Scrubber::production();
        let long_key = "A".repeat(40);
        let result = s.scrub(&format!("key: {}", long_key));
        assert!(result.safe_message.contains("[REDACTED]"));
    }

    #[test]
    fn scrubber_detects_sensitive() {
        let s = Scrubber::production();
        assert!(s.contains_sensitive("token=abc123"));
        assert!(s.contains_sensitive("password: secret"));
        assert!(!s.contains_sensitive("hello world"));
    }

    #[test]
    fn scrubber_truncates_long_messages() {
        let s = Scrubber::production();
        let long_msg = "x".repeat(600);
        let result = s.scrub(&long_msg);
        assert!(result.safe_message.contains("[TRUNCATED]"));
    }

    #[test]
    fn scrubber_preserves_non_sensitive() {
        let s = Scrubber::production();
        let result = s.scrub("instance created successfully");
        assert_eq!(result.redacted_count, 0);
        assert_eq!(result.safe_message, "instance created successfully");
    }
}
