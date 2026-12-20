//! 内核层（Kernel Guard Layer）— 崩溃转退出码 + 凭证防泄露 + 缓存保护 + 威胁降速
//!
//! 位于应用逻辑和操作系统之间的最后一道防线：
//!
//! 1. **退出码 (ExitCode)** — 38 条退出码分类，对齐 systemd/LSB 规范
//! 2. **崩溃处理 (PanicHandler)** — catch_unwind 捕获 panic，转换为退出码
//! 3. **凭证擦除 (Scrubber)** — 从错误消息/日志/堆栈中擦除敏感数据
//! 4. **安全金库 (Vault)** — 凭证安全存储，Drop 时零化内存
//! 5. **内核守卫 (Guard)** — 包裹主循环，捕获所有崩溃并安全退出
//! 6. **内核缓存 (Cache)** — 防过长 + TTL + LRU + 零化淘汰，拒绝缓存凭证
//! 7. **自动销毁 (AutoDestruct)** — 倒计时销毁 + 安全事件触发 + 多遍覆写
//! 8. **威胁降速 (Throttle)** — 外部威胁检测 + 分级降速 + 断路器保护内核
//!
//! # 架构定位
//!
//! ```text
//! ┌─────────────────────────────────────────┐
//! │     应用层 (API Server / Edge / etc)     │
//! ├─────────────────────────────────────────┤
//! │     内核层 (Kernel Guard Layer)          │
//! │  Guard → PanicHandler → Scrubber → Vault │
//! │  Cache → AutoDestruct → Throttle         │
//! ├─────────────────────────────────────────┤
//! │     Rust Runtime (std / panic / alloc)   │
//! └─────────────────────────────────────────┘
//! ```
//!
//! # 安全保证
//!
//! - **不泄露凭证**：panic 消息经过 Scrubber 擦除后才写入日志/响应
//! - **不暴露堆栈**：生产模式下不输出 backtrace，仅记录退出码
//! - **零化内存**：Vault 和 Cache 中的数据在 Drop 时被零化（zeroize）
//! - **安全退出**：退出前调用 `secure_shutdown()` 擦除所有敏感内存
//! - **防过长**：缓存条目超过 MAX_ENTRY_BYTES 直接拒绝
//! - **自动销毁**：安全事件触发多遍覆写销毁
//! - **威胁降速**：外部威胁时降低第三方/MCP 处理速度，保护内核
//!
//! 署名: GLM

pub mod exit_code;
pub mod panic_handler;
pub mod scrubber;
pub mod vault;
pub mod guard;
pub mod cache;
pub mod auto_destruct;
pub mod throttle;

pub use exit_code::{ExitCode, ExitCategory};
pub use panic_handler::{PanicHandler, PanicInfo, PanicAction};
pub use scrubber::{Scrubber, ScrubConfig, ScrubResult};
pub use vault::{CredentialVault, VaultEntry, VaultError};
pub use guard::{KernelGuard, GuardConfig, GuardResult};
pub use cache::{KernelCache, CacheConfig, CacheError, CacheTier, CacheStats};
pub use auto_destruct::{AutoDestructor, AutoDestructConfig, DestructTrigger, DestructLevel, DestructRecord};
pub use throttle::{ThrottleController, ThrottleConfig, ProtectionMode, ThreatLevel, CircuitState, CallSource, ThrottleDecision};

/// 内核层 Schema 版本
pub const KERNEL_SCHEMA: u32 = 1;

/// 生产模式标志 — 为 true 时禁用 backtrace 输出
pub const PROD_MODE: bool = true;

/// 最大 panic 消息长度（截断后擦除）
pub const MAX_PANIC_MSG_LEN: usize = 512;

/// Vault 最大条目数
pub const MAX_VAULT_ENTRIES: usize = 64;

/// 凭证零化填充值
pub const ZEROIZE_FILL: u8 = 0;

/// 安全退出等待超时（毫秒）
pub const SECURE_SHUTDOWN_TIMEOUT_MS: u64 = 3000;

/// 退出码分类数量
pub const EXIT_CATEGORY_COUNT: usize = 12;

/// 缓存单条目最大字节数（防过长）— 256KB
pub const MAX_CACHE_ENTRY_BYTES: usize = 256 * 1024;

/// 缓存默认容量
pub const DEFAULT_CACHE_CAPACITY: usize = 512;

/// 缓存默认 TTL（秒）
pub const DEFAULT_CACHE_TTL_SECS: u64 = 300;

/// 自动销毁覆写遍数
pub const WIPE_PASSES: u8 = 4;

/// 降速洪流检测窗口（秒）
pub const FLOOD_WINDOW_SECS: u64 = 10;

/// 降速洪流阈值
pub const FLOOD_THRESHOLD: u32 = 50;
