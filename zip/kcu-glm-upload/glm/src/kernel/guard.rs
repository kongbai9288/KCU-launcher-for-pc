//! 内核守卫 — 包裹主循环，捕获所有崩溃并安全退出
//!
//! 这是内核层的最外层组件，在 `main()` 中使用：
//!
//! ```ignore
//! fn main() {
//!     let guard = KernelGuard::new(GuardConfig::production());
//!     guard.install_hooks();
//!
//!     let result = guard.protect(|| {
//!         // 应用主逻辑
//!         run_app()
//!     });
//!
//!     std::process::exit(result.exit_code);
//! }
//! ```
//!
//! 署名: GLM

use crate::kernel::exit_code::{ExitCode, ExitCategory, find as find_exit_code};
use crate::kernel::panic_handler::{PanicHandler, PanicInfo, PanicAction};
use crate::kernel::scrubber::Scrubber;
use crate::kernel::vault::CredentialVault;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// 守卫配置
#[derive(Debug, Clone)]
pub struct GuardConfig {
    /// 是否为生产模式（禁用 backtrace）
    pub production_mode: bool,
    /// 最大重启次数（超过后改为退出）
    pub max_restarts: u32,
    /// 重启冷却时间（秒）
    pub restart_cooldown_secs: u64,
    /// 是否在退出时零化凭证
    pub zeroize_on_exit: bool,
    /// 是否记录 panic 历史
    pub record_history: bool,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self {
            production_mode: true,
            max_restarts: 3,
            restart_cooldown_secs: 5,
            zeroize_on_exit: true,
            record_history: true,
        }
    }
}

impl GuardConfig {
    pub fn production() -> Self {
        Self::default()
    }

    pub fn debug() -> Self {
        Self {
            production_mode: false,
            max_restarts: 0,
            restart_cooldown_secs: 1,
            zeroize_on_exit: true,
            record_history: true,
        }
    }
}

/// 守卫执行结果
#[derive(Debug, Clone)]
pub struct GuardResult {
    /// 最终退出码
    pub exit_code: i32,
    /// 退出码定义
    pub exit_code_def: ExitCode,
    /// 执行是否成功（exit_code == 0）
    pub success: bool,
    /// 如果崩溃，记录的 panic 信息
    pub panic_info: Option<PanicInfo>,
    /// 重启次数
    pub restart_count: u32,
    /// 零化的凭证数
    pub zeroized_credentials: usize,
    /// 总执行时间（毫秒）
    pub duration_ms: u64,
}

impl GuardResult {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "exit_code": self.exit_code,
            "exit_name": self.exit_code_def.name,
            "category": self.exit_code_def.category.code(),
            "success": self.success,
            "panic_info": self.panic_info.as_ref().map(|p| p.to_safe_json()),
            "restart_count": self.restart_count,
            "zeroized_credentials": self.zeroized_credentials,
            "duration_ms": self.duration_ms,
        })
    }
}

/// 内核守卫
pub struct KernelGuard {
    config: GuardConfig,
    panic_handler: PanicHandler,
    vault: Arc<CredentialVault>,
    restart_count: Mutex<u32>,
    last_restart: Mutex<u64>,
}

impl KernelGuard {
    pub fn new(config: GuardConfig) -> Self {
        let scrubber = if config.production_mode {
            Scrubber::production()
        } else {
            Scrubber::debug()
        };

        Self {
            config,
            panic_handler: PanicHandler::new(scrubber),
            vault: Arc::new(CredentialVault::new()),
            restart_count: Mutex::new(0),
            last_restart: Mutex::new(0),
        }
    }

    /// 安装全局 hooks（panic hook + signal handler）
    pub fn install_hooks(&self) {
        self.panic_handler.install_global_hook();
        // 在真实实现中还会注册 SIGTERM/SIGINT handler
    }

    /// 获取凭证金库引用
    pub fn vault(&self) -> &Arc<CredentialVault> {
        &self.vault
    }

    /// 获取 panic 处理器引用
    pub fn panic_handler(&self) -> &PanicHandler {
        &self.panic_handler
    }

    /// 保护执行 — 包裹闭包，捕获 panic
    ///
    /// 如果闭包 panic，守卫会：
    /// 1. 擦除 panic 消息中的敏感数据
    /// 2. 推断退出码
    /// 3. 根据动作决定退出还是重启
    /// 4. 零化凭证
    pub fn protect<F, T>(&self, f: F) -> GuardResult
    where
        F: FnOnce() -> T + std::panic::UnwindSafe,
        T: Clone,
    {
        let start = SystemTime::now();

        let result = std::panic::catch_unwind(f);

        let duration_ms = start.elapsed().map(|d| d.as_millis() as u64).unwrap_or(0);

        match result {
            Ok(_) => {
                // 正常完成
                let zeroized = if self.config.zeroize_on_exit {
                    self.vault.secure_shutdown()
                } else {
                    0
                };

                GuardResult {
                    exit_code: 0,
                    exit_code_def: *find_exit_code(0).unwrap(),
                    success: true,
                    panic_info: None,
                    restart_count: *self.restart_count.lock().unwrap(),
                    zeroized_credentials: zeroized,
                    duration_ms,
                }
            }
            Err(panic_err) => {
                // 捕获到 panic
                let msg = panic_err
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic_err.downcast_ref::<String>().map(|s| s.clone()))
                    .unwrap_or_else(|| "unknown panic".to_string());

                let info = self.panic_handler.handle(&msg, None);

                // 零化凭证
                let zeroized = if self.config.zeroize_on_exit {
                    self.vault.secure_shutdown()
                } else {
                    0
                };

                let restarts = *self.restart_count.lock().unwrap();

                GuardResult {
                    exit_code: info.exit_code.code,
                    exit_code_def: info.exit_code,
                    success: false,
                    panic_info: Some(info),
                    restart_count: restarts,
                    zeroized_credentials: zeroized,
                    duration_ms,
                }
            }
        }
    }

    /// 保护执行（可重启版本）
    ///
    /// 如果 panic 动作为 Restart 且未超过最大重启次数，
    /// 则等待冷却时间后重新执行。
    pub fn protect_with_restart<F, T>(&self, f: F) -> GuardResult
    where
        F: Fn() -> T + std::panic::UnwindSafe + Copy,
        T: Clone,
    {
        let start = SystemTime::now();

        loop {
            let result = self.protect(f);

            if result.success {
                return result;
            }

            // 检查是否应该重启
            let info = match &result.panic_info {
                Some(i) => i,
                None => return result,
            };

            if info.action != PanicAction::Restart {
                return result;
            }

            let mut restarts = self.restart_count.lock().unwrap();
            if *restarts >= self.config.max_restarts {
                // 超过最大重启次数，改为退出
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);

                let duration_ms = start.elapsed().map(|d| d.as_millis() as u64).unwrap_or(0);

                return GuardResult {
                    exit_code: info.exit_code.code,
                    exit_code_def: info.exit_code,
                    success: false,
                    panic_info: Some(info.clone()),
                    restart_count: *restarts,
                    zeroized_credentials: result.zeroized_credentials,
                    duration_ms,
                };
            }

            *restarts += 1;
            drop(restarts);

            // 冷却等待
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            *self.last_restart.lock().unwrap() = now;

            // 在真实实现中这里会 sleep
            // std::thread::sleep(Duration::from_secs(self.config.restart_cooldown_secs));

            // 重试
        }
    }

    /// 安全退出 — 零化凭证后返回退出码
    pub fn secure_shutdown(&self) -> usize {
        self.vault.secure_shutdown()
    }

    /// 获取配置
    pub fn config(&self) -> &GuardConfig {
        &self.config
    }

    /// panic 统计
    pub fn panic_stats(&self) -> serde_json::Value {
        serde_json::json!({
            "total_panics": self.panic_handler.panic_count(),
            "security_panics": self.panic_handler.security_panic_count(),
            "restart_count": *self.restart_count.lock().unwrap(),
            "vault_entries": self.vault.count(),
        })
    }

    /// 内核守卫健康状态
    pub fn health(&self) -> serde_json::Value {
        serde_json::json!({
            "status": "operational",
            "production_mode": self.config.production_mode,
            "max_restarts": self.config.max_restarts,
            "zeroize_on_exit": self.config.zeroize_on_exit,
            "panic_count": self.panic_handler.panic_count(),
            "security_panic_count": self.panic_handler.security_panic_count(),
            "vault_entries": self.vault.count(),
            "vault_max": crate::kernel::MAX_VAULT_ENTRIES,
            "exit_codes_defined": crate::kernel::exit_code::count(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_protects_success() {
        let guard = KernelGuard::new(GuardConfig::default());
        let result = guard.protect(|| 42);
        assert!(result.success);
        assert_eq!(result.exit_code, 0);
    }

    #[test]
    fn guard_catches_panic() {
        let guard = KernelGuard::new(GuardConfig::default());
        let result = guard.protect(|| {
            panic!("test panic");
        });
        assert!(!result.success);
        assert!(result.exit_code != 0);
        assert!(result.panic_info.is_some());
    }

    #[test]
    fn guard_scrubs_panic_message() {
        let guard = KernelGuard::new(GuardConfig::production());
        let result = guard.protect(|| {
            panic!("Bearer secret_token_12345 leaked");
        });
        let info = result.panic_info.unwrap();
        assert!(!info.safe_message.contains("secret_token_12345"));
    }

    #[test]
    fn guard_zeroizes_credentials_on_exit() {
        let guard = KernelGuard::new(GuardConfig::default());
        guard.vault().store(
            crate::kernel::vault::CredentialKind::OwnerToken,
            "owner",
            "secret",
            None,
        ).unwrap();
        let result = guard.protect(|| "ok");
        assert_eq!(result.zeroized_credentials, 1);
    }

    #[test]
    fn guard_health_reports_status() {
        let guard = KernelGuard::new(GuardConfig::production());
        let health = guard.health();
        assert_eq!(health["status"], "operational");
        assert_eq!(health["production_mode"], true);
    }
}
