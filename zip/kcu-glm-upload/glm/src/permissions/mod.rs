//! 安卓式细权限系统 — 模块入口
//!
//! 设计参考 Android Runtime Permissions 模型，对齐项目现有的：
//! - `api_catalog.rs` 的三层安全模型 (Outer/Inner/Core)
//! - `api_registry.rs` 的 capabilities 和 SENSITIVE_CAPABILITIES
//! - `consent.rs` 的授权同意流程
//! - `extension_gate.rs` 的门控安装流程
//!
//! # 权限分级（对齐 Android Protection Level）
//!
//! | 级别 | 对应 Android | 说明 |
//! |------|-------------|------|
//! | Normal | normal | 安装时自动授予，不需用户确认 |
//! | Dangerous | dangerous | 运行时请求，需用户确认 |
//! | Signature | signature | 仅签名匹配的插件可获得 |
//! | Special | special | 仅 Owner 可授予 |
//!
//! # 权限分组（对齐 Android Permission Groups）
//!
//! 权限按功能域分组，用户按组授权而非逐条授权。
//!
//! 署名: GLM

pub mod catalog;
pub mod manifest;
pub mod runtime;
pub mod audit;

pub use catalog::{PermissionDef, PermissionLevel, PermissionGroup, PERMISSION_CATALOG};
pub use manifest::{PermissionManifest, ManifestEntry};
pub use runtime::{PermissionStore, GrantResult, RequestResult, PermissionState};
pub use audit::{AuditEntry, AuditLog, AuditAction};

/// 权限系统 Schema 版本
pub const PERMISSION_SCHEMA: u32 = 1;

/// 权限 ID 前缀（对齐 `api_registry::PLUGIN_PREFIX`）
pub const PERMISSION_PREFIX: &str = "perm.";

/// 最大权限数（对齐 `api_registry::MAX_CAPABILITIES`）
pub const MAX_PERMISSIONS: usize = 32;

/// 最大 manifest 声明数
pub const MAX_MANIFEST_ENTRIES: usize = 64;

/// 权限请求超时秒数（对齐 `extension_gate::PENDING_TIMEOUT_SECS`）
pub const REQUEST_TIMEOUT_SECS: u64 = 30;

/// 审计日志最大条数
pub const MAX_AUDIT_ENTRIES: usize = 4096;
