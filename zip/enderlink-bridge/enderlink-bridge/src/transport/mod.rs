//! 可插拔传输层。
//!
//! 业务层（状态机 / HTTP API / 局域网呈现）只依赖这里定义的三个 trait，
//! 因此「Mock」与「真实 EOS」可以互换而不改动任何上层代码。
//!
//! - [`mock::MockTransport`]：进程内 Lobby + 本机环回 TCP 隧道，凭据未到位时默认使用。
//! - [`eos::EosTransport`]（`--features eos`）：EOS SDK 接入骨架，等凭据与 SDK 到位后填充。

pub mod mock;
#[cfg(feature = "eos")]
pub mod eos;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::Duration;

/// 一条可读可写的双向隧道（实现方可以是 TcpStream，也可以是 EOS P2P 通道）。
///
/// 双向转发需要同时读写，因此要求能复制出第二个句柄；TCP 用 `try_clone`，
/// EOS 隧道用共享收包队列 + 共享 runtime 实现。
pub trait Duplex: Read + Write + Send {
    fn clone_duplex(&self) -> io::Result<BoxedDuplex>;
    fn shutdown(&self) -> io::Result<()> {
        Ok(())
    }
}

impl Duplex for TcpStream {
    fn clone_duplex(&self) -> io::Result<BoxedDuplex> {
        Ok(Box::new(self.try_clone()?))
    }

    fn shutdown(&self) -> io::Result<()> {
        TcpStream::shutdown(self, Shutdown::Both)
    }
}

pub type BoxedDuplex = Box<dyn Duplex>;

/// 房主发布到 Lobby 的信息。
///
/// 安全约束（沿用 EnderLink）：**Lobby 上只放 `SHA-256(房间号)` 的哈希**、
/// 版本号和「是否需要密码」；明文房间号、密码都不出现在 Lobby 属性里。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Announcement {
    /// `SHA-256(房间号)` 十六进制，Lobby 唯一可搜索属性。
    pub lobby_key: String,
    /// 联机协议版本，不一致时拒绝连接。
    pub version: String,
    /// 是否需要密码。
    pub has_password: bool,
    /// 明文房间号，仅本地保存用于握手校验，不发布到 Lobby。
    pub room_code: String,
}

/// 对端身份。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerInfo {
    /// EOS ProductUserId（Mock 下为随机本地标识），用于封禁与日志。
    pub device_id: String,
}

/// 房主侧句柄：持续接受新隧道。
pub trait HostHandle: Send {
    /// 非阻塞取一条新隧道；`Ok(None)` 表示暂时没有新连接。
    fn accept(&mut self) -> Result<Option<(PeerInfo, BoxedDuplex)>, TransportError>;
    /// 关闭房间（撤销 Lobby）。
    fn close(&mut self);
}

/// 传输后端。
pub trait Transport: Send + Sync {
    /// 后端名称，会出现在 `/meta` 与日志里。
    fn name(&self) -> &'static str;

    /// 房主：创建 Lobby 并开始接受隧道。
    fn host(&self, announcement: &Announcement) -> Result<Box<dyn HostHandle>, TransportError>;

    /// 加入方：按 Lobby 搜索键找到房主并建立一条隧道。
    fn join(&self, lobby_key: &str, timeout: Duration) -> Result<(PeerInfo, BoxedDuplex), TransportError>;
}

/// 传输层错误。
#[derive(Debug)]
pub enum TransportError {
    /// 后端尚未就绪（例如 EOS SDK / 凭据没接好）。
    NotReady(String),
    /// 找不到房间（房间已关闭或哈希不匹配）。
    NotFound,
    /// 连接超时。
    Timeout,
    /// 网络 / IO 错误。
    Io(std::io::Error),
    /// 协议或握手错误。
    Protocol(String),
    /// 房主明确拒绝。
    Rejected(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::NotReady(s) => write!(f, "传输后端尚未就绪：{s}"),
            TransportError::NotFound => f.write_str("找不到房间（房间已关闭或房间号不正确）"),
            TransportError::Timeout => f.write_str("连接房主超时"),
            TransportError::Io(e) => write!(f, "网络错误：{e}"),
            TransportError::Protocol(s) => write!(f, "协议错误：{s}"),
            TransportError::Rejected(s) => write!(f, "被房主拒绝：{s}"),
        }
    }
}

impl std::error::Error for TransportError {}

impl From<std::io::Error> for TransportError {
    fn from(e: std::io::Error) -> Self {
        TransportError::Io(e)
    }
}

/// 根据凭据与编译开关选择传输后端。
///
/// - 未启用 `eos` feature：始终返回 Mock，并在日志里说明原因。
/// - 启用 `eos` 且凭据齐全：返回真实 EOS 后端。
/// - 启用 `eos` 但凭据缺失：报错，避免悄悄降级造成误解。
pub fn select_transport(status: &crate::config::LoadStatus) -> Result<Box<dyn Transport>, TransportError> {
    #[cfg(feature = "eos")]
    {
        return match status {
            crate::config::LoadStatus::Ready(config) => Ok(Box::new(eos::EosTransport::new(config.clone()))),
            crate::config::LoadStatus::Missing(fields) => Err(TransportError::NotReady(format!(
                "已启用 eos feature 但缺少凭据：{}",
                fields.join(", ")
            ))),
        };
    }

    #[cfg(not(feature = "eos"))]
    {
        let _ = status;
        Ok(Box::new(mock::MockTransport::new()))
    }
}
