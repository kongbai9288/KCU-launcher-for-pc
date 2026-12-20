//! 隧道握手：EnderLink 的「明文房间号 + 玩家名 + 密码 + MC UUID」校验。
//!
//! 隧道建立后，加入方先发 [`Handshake`]，房主核对通过才把 TCP 连接接到本机 MC 服务器，
//! 否则回复拒绝原因。Lobby 本身只暴露 `SHA-256(房间号)`，密码不出现在 Lobby 里。

use crate::room::Room;
use crate::PROTOCOL_VERSION;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// 单条消息最大长度，防止异常长度导致巨量分配。
pub const MAX_MESSAGE: usize = 64 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Handshake {
    /// 联机协议版本；不一致直接拒绝（EnderLink 的 `kVersion` 检查）。
    pub version: String,
    /// 明文房间号。
    pub room_code: String,
    /// 玩家显示名。
    pub player_name: String,
    /// 房间密码（无密码时为 `None`）。
    pub password: Option<String>,
    /// Minecraft 玩家 UUID（离线 UUID 亦可）。
    pub uuid: String,
    /// 设备标识，用于封禁与日志。
    pub device_id: String,
}

impl Handshake {
    pub fn new(room_code: &str, player_name: &str, password: Option<&str>, uuid: &str, device_id: &str) -> Handshake {
        Handshake {
            version: PROTOCOL_VERSION.to_string(),
            room_code: room_code.to_string(),
            player_name: player_name.to_string(),
            password: password.map(|s| s.to_string()),
            uuid: uuid.to_string(),
            device_id: device_id.to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HandshakeReply {
    pub accepted: bool,
    /// 拒绝原因代码，见 [`RejectReason`]。
    pub reason: Option<String>,
}

impl HandshakeReply {
    pub fn accept() -> HandshakeReply {
        HandshakeReply { accepted: true, reason: None }
    }

    pub fn reject(reason: RejectReason) -> HandshakeReply {
        HandshakeReply { accepted: false, reason: Some(reason.as_str().to_string()) }
    }
}

/// 拒绝原因（与 EnderLink 面板中的提示一一对应）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    WrongRoom,
    PasswordRequired,
    WrongPassword,
    Locked,
    Banned,
    VersionMismatch,
}

impl RejectReason {
    pub fn as_str(self) -> &'static str {
        match self {
            RejectReason::WrongRoom => "wrong_room",
            RejectReason::PasswordRequired => "password_required",
            RejectReason::WrongPassword => "wrong_password",
            RejectReason::Locked => "locked",
            RejectReason::Banned => "banned",
            RejectReason::VersionMismatch => "version",
        }
    }

    pub fn display(self) -> &'static str {
        match self {
            RejectReason::WrongRoom => "房间号不正确",
            RejectReason::PasswordRequired => "需要房间密码",
            RejectReason::WrongPassword => "房间密码错误",
            RejectReason::Locked => "房间已锁定",
            RejectReason::Banned => "你已被房主封禁",
            RejectReason::VersionMismatch => "联机版本不一致，请双方使用同一版本",
        }
    }

    /// 从字符串还原（用于把房主的拒绝原因展示给玩家）。
    pub fn from_code(code: &str) -> Option<RejectReason> {
        [
            RejectReason::WrongRoom,
            RejectReason::PasswordRequired,
            RejectReason::WrongPassword,
            RejectReason::Locked,
            RejectReason::Banned,
            RejectReason::VersionMismatch,
        ]
        .into_iter()
        .find(|r| r.as_str() == code)
    }
}

/// 房主校验握手。
pub fn verify(handshake: &Handshake, room: &Room) -> HandshakeReply {
    if handshake.version != PROTOCOL_VERSION {
        return HandshakeReply::reject(RejectReason::VersionMismatch);
    }
    if handshake.room_code != room.code {
        return HandshakeReply::reject(RejectReason::WrongRoom);
    }
    if room.is_banned(&handshake.device_id) {
        return HandshakeReply::reject(RejectReason::Banned);
    }
    if room.locked {
        return HandshakeReply::reject(RejectReason::Locked);
    }
    if room.password.is_some() && handshake.password.is_none() {
        return HandshakeReply::reject(RejectReason::PasswordRequired);
    }
    if !room.check_password(handshake.password.as_deref()) {
        return HandshakeReply::reject(RejectReason::WrongPassword);
    }
    HandshakeReply::accept()
}

/// 写一条长度前缀（4 字节大端）+ JSON 消息。
pub fn write_message<W: Write, T: Serialize>(writer: &mut W, value: &T) -> io::Result<()> {
    let body = serde_json::to_vec(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    writer.write_all(&(body.len() as u32).to_be_bytes())?;
    writer.write_all(&body)?;
    writer.flush()
}

/// 读一条消息；会一直阻塞到读满或超时（超时由底层流的 read timeout 决定）。
pub fn read_message<R: Read, T: DeserializeOwned>(reader: &mut R) -> io::Result<T> {
    let mut header = [0u8; 4];
    reader.read_exact(&mut header)?;
    let len = u32::from_be_bytes(header) as usize;
    if len > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "handshake message too large"));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_roundtrip() {
        let hs = Handshake::new("ABCD2345", "Steve", Some("pass1234"), "uuid-1", "device-1");
        let mut buf = Vec::new();
        write_message(&mut buf, &hs).unwrap();
        let decoded: Handshake = read_message(&mut buf.as_slice()).unwrap();
        assert_eq!(decoded, hs);
    }

    #[test]
    fn verify_rejections() {
        let mut room = Room::from_code("ABCD2345").unwrap();
        let hs = Handshake::new("ABCD2345", "Alex", None, "u", "d");
        assert_eq!(verify(&hs, &room), HandshakeReply::accept());

        room.set_password(Some("pass1234")).unwrap();
        assert_eq!(verify(&hs, &room).reason, Some("password_required".into()));
        assert_eq!(verify(&Handshake::new("ABCD2345", "Alex", Some("bad"), "u", "d"), &room).reason, Some("wrong_password".into()));
        assert_eq!(verify(&Handshake::new("ABCD2345", "Alex", Some("pass1234"), "u", "d"), &room), HandshakeReply::accept());

        room.lock();
        assert_eq!(verify(&Handshake::new("ABCD2345", "Alex", Some("pass1234"), "u", "d"), &room).reason, Some("locked".into()));
        room.unlock();

        room.ban("d");
        assert_eq!(verify(&Handshake::new("ABCD2345", "Alex", Some("pass1234"), "u", "d"), &room).reason, Some("banned".into()));
    }

    #[test]
    fn version_mismatch() {
        let room = Room::from_code("ABCD2345").unwrap();
        let mut hs = Handshake::new("ABCD2345", "Alex", None, "u", "d");
        hs.version = "9.9.9".into();
        assert_eq!(verify(&hs, &room).reason, Some("version".into()));
    }
}
