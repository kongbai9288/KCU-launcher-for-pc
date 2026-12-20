//! 自检层（Diagnostics Layer）— 启动器运行时自我诊断系统
//!
//! 在 API Server、边缘区、权限系统之上提供统一的自我检查能力：
//!
//! 1. **检查定义 (Checks)** — 50+ 条自检规则，覆盖 6 个检查域
//! 2. **执行引擎 (Runner)** — 串行/选择性执行检查项，汇总为报告
//! 3. **报告系统 (Report)** — 结构化报告（pass/warn/fail），支持历史回溯
//! 4. **校验规则 (Rules)** — 架构完整性约束，对齐内核不变式
//!
//! # 架构定位
//!
//! ```text
//! ┌────────────────────────────────────────────┐
//! │           自检层 (Diagnostics)              │
//! │  Checks → Runner → Report → Rules          │
//! ├──────────────┬──────────┬──────────────────┤
//! │  API Server  │   Edge   │   Permissions    │
//! │  (handlers)  │ (gateway)│   (catalog)      │
//! ├──────────────┴──────────┴──────────────────┤
//! │              kcu-core (envelope)            │
//! └────────────────────────────────────────────┘
//! ```
//!
//! # 检查域
//!
//! | 域 | 检查内容 | 对齐模块 |
//! |----|---------|---------|
//! | core | 信封格式、传输约束、内核不变式 | `core::envelope`, `core::lan_channel` |
//! | api_server | 路由完整性、信封响应、确认机制 | `api_server::router`, `api_server::handlers` |
//! | permissions | 权限目录完整性、覆盖率、Manifest 一致性 | `permissions::catalog`, `permissions::runtime` |
//! | edge | 网关黑名单、设备配对状态、缓存健康 | `edge::gateway`, `edge::discovery`, `edge::cache` |
//! | security | 黑名单拦截、凭证不出域、签名验证 | `permissions::audit`, `edge::gateway` |
//! | runtime | 内存状态、待处理请求、审计日志完整性 | `permissions::runtime`, `permissions::audit` |
//!
//! 署名: GLM

pub mod checks;
pub mod runner;
pub mod report;
pub mod rules;

pub use checks::{CheckDef, CheckDomain, CheckSeverity, CheckStatus, CHECK_REGISTRY};
pub use runner::{CheckRunner, RunOptions, RunResult};
pub use report::{DiagReport, ReportSummary, ReportHistory};
pub use rules::{ValidationRule, RuleResult, RULES};

/// 自检层 Schema 版本
pub const DIAG_SCHEMA: u32 = 1;

/// 最大报告保留数
pub const MAX_REPORTS: usize = 256;

/// 单次检查超时秒数
pub const CHECK_TIMEOUT_SECS: u64 = 10;

/// 默认自检间隔（秒）
pub const DEFAULT_CHECK_INTERVAL_SECS: u64 = 300; // 5 分钟

/// 检查域数量
pub const DOMAIN_COUNT: usize = 6;

/// 严重级别 — 对齐 `consent.rs` 的隐私授权等级
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// 信息 — 无需关注
    Info,
    /// 警告 — 建议修复但不阻塞
    Warn,
    /// 严重 — 影响功能，应尽快修复
    Fail,
    /// 致命 — 安全风险或数据丢失风险
    Fatal,
}

impl Severity {
    pub fn code(&self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warn => "warn",
            Severity::Fail => "fail",
            Severity::Fatal => "fatal",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "info" => Some(Severity::Info),
            "warn" => Some(Severity::Warn),
            "fail" => Some(Severity::Fail),
            "fatal" => Some(Severity::Fatal),
            _ => None,
        }
    }

    /// 是否阻塞（Fatal 和 Fail 阻塞）
    pub fn is_blocking(&self) -> bool {
        matches!(self, Severity::Fail | Severity::Fatal)
    }
}
