//! 崩溃处理器 — 捕获 panic，转换为退出码
//!
//! 对齐 Rust 的 `catch_unwind` 和 `panic::set_hook` 机制。
//! 在生产模式下：
//! 1. panic 消息经过 Scrubber 擦除后才记录
//! 2. 不输出 backtrace
//! 3. 转换为结构化退出码
//!
//! 署名: GLM

use crate::kernel::exit_code::{ExitCode, from_panic_message};
use crate::kernel::scrubber::{Scrubber, ScrubResult};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Panic 动作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicAction {
    /// 记录并退出
    Exit,
    /// 记录并继续（仅非 Fatal 域）
    Continue,
    /// 记录并重启（对齐 dispatcher 的重启策略）
    Restart,
}

impl PanicAction {
    pub fn code(&self) -> &'static str {
        match self {
            PanicAction::Exit => "exit",
            PanicAction::Continue => "continue",
            PanicAction::Restart => "restart",
        }
    }
}

/// Panic 信息记录
#[derive(Debug, Clone)]
pub struct PanicInfo {
    /// 时间戳
    pub timestamp: u64,
    /// 原始消息（仅内存中，不输出）
    pub raw_message: String,
    /// 擦除后的安全消息
    pub safe_message: String,
    /// 推断的退出码
    pub exit_code: ExitCode,
    /// 擦除结果
    pub scrub_result: ScrubResult,
    /// panic 位置（文件:行号）
    pub location: Option<String>,
    /// 决定的动作
    pub action: PanicAction,
    /// 是否安全相关
    pub security: bool,
}

impl PanicInfo {
    pub fn to_safe_json(&self) -> serde_json::Value {
        serde_json::json!({
            "timestamp": self.timestamp,
            "safe_message": self.safe_message,
            "exit_code": self.exit_code.code,
            "exit_name": self.exit_code.name,
            "category": self.exit_code.category.code(),
            "redacted_count": self.scrub_result.redacted_count,
            "detected_types": self.scrub_result.detected_types,
            "location": self.location,
            "action": self.action.code(),
            "security": self.security,
        })
    }

    /// 安全日志行（不含敏感数据）
    pub fn to_log_line(&self) -> String {
        format!(
            "[{}] exit_code={} ({}) action={} security={} msg={}",
            self.timestamp,
            self.exit_code.code,
            self.exit_code.name,
            self.action.code(),
            self.security,
            self.safe_message,
        )
    }
}

/// 崩溃处理器
pub struct PanicHandler {
    scrubber: Scrubber,
    history: Mutex<Vec<PanicInfo>>,
    max_history: usize,
}

impl PanicHandler {
    pub fn new(scrubber: Scrubber) -> Self {
        Self {
            scrubber,
            history: Mutex::new(Vec::new()),
            max_history: 128,
        }
    }

    pub fn production() -> Self {
        Self::new(Scrubber::production())
    }

    /// 处理 panic 消息，返回 PanicInfo
    ///
    /// 这是核心方法：
    /// 1. 擦除敏感数据
    /// 2. 推断退出码
    /// 3. 决定动作
    /// 4. 记录历史
    pub fn handle(&self, msg: &str, location: Option<&str>) -> PanicInfo {
        // 1. 擦除
        let scrub_result = self.scrubber.scrub(msg);

        // 2. 推断退出码 — 从原始消息推断（仅内存中）
        //    不从擦除后的消息推断，因为擦除后关键词已被 [REDACTED] 替换
        let exit_code = from_panic_message(msg);

        // 3. 决定动作
        let action = self.decide_action(&exit_code);

        // 4. 时间戳
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let info = PanicInfo {
            timestamp: now,
            raw_message: msg.to_string(), // 仅内存中
            safe_message: scrub_result.safe_message.clone(),
            exit_code,
            scrub_result,
            location: location.map(|s| s.to_string()),
            action,
            security: exit_code.security,
        };

        // 5. 记录历史
        {
            let mut history = self.history.lock().unwrap();
            history.push(info.clone());
            if history.len() > self.max_history {
                history.remove(0);
            }
        }

        info
    }

    /// 根据退出码决定动作
    fn decide_action(&self, code: &ExitCode) -> PanicAction {
        match code.category {
            // 安全相关 — 必须退出
            crate::kernel::exit_code::ExitCategory::Credential
            | crate::kernel::exit_code::ExitCategory::Permission => PanicAction::Exit,
            // 内存相关 — 必须退出
            crate::kernel::exit_code::ExitCategory::Memory => PanicAction::Exit,
            // 核心不可恢复 — 退出
            crate::kernel::exit_code::ExitCategory::Core => PanicAction::Exit,
            // 信号 — 退出
            crate::kernel::exit_code::ExitCategory::Signal => PanicAction::Exit,
            // API / 插件 / 边缘 — 可重启
            crate::kernel::exit_code::ExitCategory::Api
            | crate::kernel::exit_code::ExitCategory::Plugin
            | crate::kernel::exit_code::ExitCategory::Edge => PanicAction::Restart,
            // IO / 配置 / 通用 — 退出
            _ => PanicAction::Exit,
        }
    }

    /// 获取历史记录
    pub fn history(&self) -> Vec<PanicInfo> {
        self.history.lock().unwrap().clone()
    }

    /// 最近一次 panic
    pub fn last_panic(&self) -> Option<PanicInfo> {
        self.history.lock().unwrap().last().cloned()
    }

    /// panic 总数
    pub fn panic_count(&self) -> usize {
        self.history.lock().unwrap().len()
    }

    /// 安全相关的 panic 数
    pub fn security_panic_count(&self) -> usize {
        self.history.lock().unwrap().iter().filter(|p| p.security).count()
    }

    /// 清空历史
    pub fn clear_history(&self) {
        self.history.lock().unwrap().clear();
    }

    /// 安装全局 panic hook
    ///
    /// 在 `main()` 开头调用，替换默认的 panic hook。
    /// 生产模式下不输出 backtrace，仅记录擦除后的消息。
    pub fn install_global_hook(&self) {
        let scrubber = std::sync::Arc::new(self.scrubber.clone());
        std::panic::set_hook(Box::new(move |info| {
            let msg = info.payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().map(|s| s.clone()))
                .unwrap_or_else(|| "unknown panic".to_string());

            let location = info.location().map(|l| format!("{}:{}", l.file(), l.line()));

            let scrub_result = scrubber.scrub(&msg);
            let exit_code = from_panic_message(&scrub_result.safe_message);

            // 仅输出安全消息，不输出 backtrace
            if crate::kernel::PROD_MODE {
                eprintln!(
                    "[KERNEL] panic: exit_code={} ({}) redacted={} msg={}",
                    exit_code.code,
                    exit_code.name,
                    scrub_result.redacted_count,
                    scrub_result.safe_message,
                );
            } else {
                eprintln!("[KERNEL] panic: {} (raw: {})", scrub_result.safe_message, msg);
            }
        }));
    }
}

impl Clone for Scrubber {
    fn clone(&self) -> Self {
        Self::new(self.config().clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_panic_scrubs_credentials() {
        let handler = PanicHandler::production();
        let info = handler.handle("token=Bearer abc123def456 leaked", Some("src/core.rs:42"));
        assert!(!info.safe_message.contains("abc123def456"));
        assert!(info.scrub_result.redacted_count > 0);
        assert!(info.security);
    }

    #[test]
    fn handle_panic_infers_exit_code() {
        let handler = PanicHandler::production();
        let info = handler.handle("out of memory in allocation", None);
        assert_eq!(info.exit_code.code, 70);
        assert_eq!(info.action, PanicAction::Exit);
    }

    #[test]
    fn handle_panic_credential_is_security() {
        let handler = PanicHandler::production();
        let info = handler.handle("credential leak detected", None);
        assert!(info.security);
        assert_eq!(info.action, PanicAction::Exit);
    }

    #[test]
    fn handle_panic_api_restartable() {
        let handler = PanicHandler::production();
        let info = handler.handle("api bind failed on port", None);
        assert_eq!(info.action, PanicAction::Restart);
    }

    #[test]
    fn history_records_panics() {
        let handler = PanicHandler::production();
        handler.handle("error 1", None);
        handler.handle("error 2", None);
        assert_eq!(handler.panic_count(), 2);
    }

    #[test]
    fn log_line_does_not_contain_raw() {
        let handler = PanicHandler::production();
        let info = handler.handle("Bearer secret_token_123 leaked", None);
        let log = info.to_log_line();
        assert!(!log.contains("secret_token_123"));
    }
}
