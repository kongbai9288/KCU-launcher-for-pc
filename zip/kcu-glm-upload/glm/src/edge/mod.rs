//! 边缘区（Edge Zone）— 模块入口
//!
//! 边缘区是 KCU Launcher 在核心和外部之间的缓冲层，提供：
//!
//! 1. **边缘网关 (Gateway)** — 受控的远程 API 代理，允许局域网设备访问启动器 API
//! 2. **设备发现 (Discovery)** — LAN 设备发现与配对，扩展 `core::lan_channel`
//! 3. **跨设备同步 (Sync)** — 实例/配置/插件在配对设备间同步
//! 4. **边缘缓存 (Cache)** — 离线缓存层，保证断网时核心功能可用
//!
//! # 架构定位
//!
//! ```text
//! ┌──────────┐     ┌──────────────────────┐     ┌──────────┐
//! │ 手机 App │◄───►│   Edge Zone (边缘区)  │◄───►│  内核    │
//! │ 远程工具 │     │  Gateway/Discovery/   │     │ kcu-core │
//! │ 其他 PC  │     │  Sync/Cache           │     │          │
//! └──────────┘     └──────────────────────┘     └──────────┘
//! ```
//!
//! # 安全边界
//!
//! - 边缘网关仅代理 Outer 层 API（对齐 `Transport::OwnLocalBroker`）
//! - 所有远程请求必须经过配对验证（对齐 `lan_channel::ChannelState`）
//! - 凭证操作不经过边缘区（对齐 `Transport::local_only()`）
//! - 边缘缓存不存储敏感数据
//!
//! 署名: GLM

pub mod gateway;
pub mod discovery;
pub mod sync;
pub mod cache;

pub use gateway::{EdgeGateway, GatewayConfig, ProxyDecision, ProxyResult};
pub use discovery::{DeviceRegistry, DeviceInfo, DeviceStatus, PairingCode};
pub use sync::{SyncManager, SyncState, SyncDirection, SyncConflict};
pub use cache::{EdgeCache, CacheEntry, CachePolicy};

/// 边缘区 Schema 版本
pub const EDGE_SCHEMA: u32 = 1;

/// 边缘区默认端口（与 API Server 端口区分）
pub const EDGE_DEFAULT_PORT: u16 = 9877;

/// 最大配对设备数
pub const MAX_PAIRED_DEVICES: usize = 8;

/// 最大缓存条目数
pub const MAX_CACHE_ENTRIES: usize = 512;

/// 最大缓存条目大小（字节）
pub const MAX_CACHE_ENTRY_BYTES: usize = 256 * 1024; // 256KB

/// 边缘请求超时秒数
pub const EDGE_REQUEST_TIMEOUT_SECS: u64 = 15;

/// 同步冲突解决策略
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// 本地优先
    LocalWins,
    /// 远程优先
    RemoteWins,
    /// 最新时间戳优先
    LatestWins,
    /// 手动解决（返回冲突让用户选择）
    Manual,
}

impl ConflictResolution {
    pub fn code(&self) -> &'static str {
        match self {
            ConflictResolution::LocalWins => "local_wins",
            ConflictResolution::RemoteWins => "remote_wins",
            ConflictResolution::LatestWins => "latest_wins",
            ConflictResolution::Manual => "manual",
        }
    }
}
