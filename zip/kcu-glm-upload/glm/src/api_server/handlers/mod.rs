//! 处理器模块入口 — 各域 API 处理器
//!
//! 每个处理器函数签名为:
//! `fn(ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope`
//!
//! 处理器通过 `Envelope` 返回结果，数据放在 payload 中。
//! 处理器不直接访问网络或文件系统，通过内核 `ApiRegistry` 间接调用。
//!
//! 署名: GLM

pub mod system;
pub mod instance;
pub mod plugin;
pub mod download;
pub mod update;
pub mod config;
pub mod ai;
pub mod search;
pub mod notice;
pub mod world;
