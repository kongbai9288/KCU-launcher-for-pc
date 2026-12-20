//! # enderlink-bridge
//!
//! **陶瓦联机形状的接口，EnderLink 方式的连接内核。**
//!
//! 启动器按集成 [陶瓦联机](https://github.com/burningtnt/Terracotta) 的方式调用本程序：
//! `enderlink-bridge --hmcl <port-file>`，然后访问 `http://127.0.0.1:{port}` 的
//! `/meta`、`/state`、`/state/scanning`、`/state/guesting`、`/state/ide`、`/panic`。
//! 状态机、字段、错误码、端口发现、锁文件全部对齐，启动器侧的集成代码无需改动。
//!
//! 但底层走的不是 EasyTier，而是 EnderLink 那套连接方式：
//! EOS 匿名设备登录 → 以 `SHA-256(房间号)` 为唯一可搜索属性创建 Lobby →
//! P2P 打洞 / 中继隧道 → 把房间伪装成「局域网世界」出现在游戏多人列表。
//!
//! ## 凭据与后端状态（2026-12-05）
//!
//! 五项 EOS 凭据已写入 `eos.properties`（0600、忽略、不进交付包），客户端策略已改为
//! Peer2Peer，真实 EOS SDK v1.20.1.2 通过 `eos-sys` 预生成 FFI 绑定接入并实测匿名登录成功。
//!
//! - 默认构建使用 [`transport::MockTransport`]：进程内 Lobby + 本机环回 P2P 隧道，
//!   完整跑通开房 / 加入 / 状态流转 / 数据转发，可直接用于启动器联调与单元测试。
//! - `--features eos` 编译时使用 [`transport::eos::EosTransport`]：EOS 匿名设备登录 +
//!   Lobby + P2P 隧道。`--eos-selftest` 会真实初始化 SDK 并登录，验证凭据与策略。
//! - 编译需设置 `EOS_SDK_DIR` 指向本机 SDK；运行时把 `libEOSSDK-*-Shipping` 动态库放到
//!   可执行文件旁（Linux 使用 `$ORIGIN` rpath）。SDK 不进工程、不进交付包。
//! - 所有 EOS 调用（含初始化）固定在单一 pump 线程，退出前在同一线程完成
//!   `EOS_Platform_Release` + `EOS_Shutdown`。
//!
//! 用 `enderlink-bridge --check-config` 查看凭据状态。切换后端时业务层零改动。

pub mod config;
pub mod controller;
pub mod handshake;
pub mod http;
pub mod lan;
pub mod lock;
pub mod logging;
pub mod meta;
pub mod proxy;
pub mod room;
pub mod transport;

pub use config::{EosConfig, LoadStatus};
pub use controller::{AppStateView, Controller, ExceptionKind, Profile, StateSnapshot};
pub use room::Room;
pub use transport::{BoxedDuplex, HostHandle, Transport};

/// 联机协议版本；房主与房客不一致时拒绝连接（与 EnderLink 的版本检查一致）。
pub const PROTOCOL_VERSION: &str = "0.1.0";

/// 本程序在房间成员列表里上报的来源标识。
pub const VENDOR: &str = "enderlink-bridge";

/// 未指定玩家名时的默认显示名（与陶瓦一致）。
pub const ANONYMOUS_HOST: &str = "Terracotta Anonymous Host";
pub const ANONYMOUS_GUEST: &str = "Terracotta Anonymous Guest";

/// 加入方伪造的局域网世界 MOTD。房主扫描端会过滤掉它，避免把假世界当成真实 MC 服务器。
pub const BRIDGE_MOTD: &str = "§6§lEOS 联机大厅（请保持联机程序运行）";

/// 官方陶瓦大厅 MOTD，扫描时同样过滤。
pub const TERRACOTTA_MOTD: &str = "§6§l双击进入陶瓦联机大厅（请保持陶瓦运行）";

/// 隧道 / HTTP 请求的统一超时。
pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(64);
