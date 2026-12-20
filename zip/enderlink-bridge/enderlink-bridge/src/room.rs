//! EnderLink 式房间：8 位房间号 + Lobby 搜索哈希 + 房间管理。
//!
//! 与陶瓦的 `U/XXXX-XXXX-XXXX-XXXX` 不同，这里沿用 EnderLink 的 **8 位房间号**
//! （字符集去掉了易混淆的 `0/O/1/I/L`）。陶瓦 HTTP API 里的 `room` 字段只是一个字符串，
//! 启动器只负责展示与回填，因此换成 8 位码不需要改启动器代码。
//!
//! Lobby 上唯一可搜索的属性是 `SHA-256(房间号)`：列出所有大厅也只看到哈希，
//! 明文房间号只在隧道建立后的握手里发送（EnderLink 的安全模型）。

use rand::{rngs::OsRng, TryRngCore};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt;

/// 房间号字符集：数字 2-9 + 大写字母（去掉 I、L、O），共 31 个。
pub const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

/// 房间号长度。
pub const CODE_LEN: usize = 8;

/// 房间密码长度范围。
pub const PASSWORD_MIN: usize = 4;
pub const PASSWORD_MAX: usize = 16;

/// 一个房间（房主侧的完整状态）。
#[derive(Clone, Debug)]
pub struct Room {
    /// 8 位房间号。
    pub code: String,
    /// `SHA-256(房间号)` 的原始字节，作为 EOS Lobby 的搜索键。
    pub code_hash: [u8; 32],
    /// 房间密码（`None` 表示无密码）。
    pub password: Option<String>,
    /// 是否锁定（不接受新玩家，已加入者不受影响）。
    pub locked: bool,
    /// 本次游戏内被封禁的设备标识。
    pub banned: HashSet<String>,
}

impl Room {
    /// 随机生成一个 8 位房间号。
    pub fn generate() -> Room {
        let mut bytes = [0u8; CODE_LEN];
        OsRng.try_fill_bytes(&mut bytes).expect("操作系统随机数不可用");
        let code: String = bytes
            .iter()
            .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
            .collect();
        Room::from_code(&code).expect("generated code is always valid")
    }

    /// 用指定房间号开房（对应 EnderLink 的 `room_code` 配置）。
    pub fn from_code(text: &str) -> Option<Room> {
        let code = Room::normalize_code(text)?;
        Some(Room {
            code_hash: sha256(code.as_bytes()),
            code,
            password: None,
            locked: false,
            banned: HashSet::new(),
        })
    }

    /// 从任意文本中宽松地解析房间号（允许大小写、连字符/空格分隔）。
    pub fn normalize_code(text: &str) -> Option<String> {
        let cleaned: String = text
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if cleaned.len() != CODE_LEN {
            return None;
        }
        cleaned
            .bytes()
            .all(|b| ALPHABET.contains(&b))
            .then_some(cleaned)
    }

    /// Lobby 搜索键：`SHA-256(房间号)` 的十六进制（小写）。
    pub fn lobby_key(&self) -> String {
        hex(&self.code_hash)
    }

    /// 设置房间密码（4–16 位字母或数字），只影响之后加入的人。
    pub fn set_password(&mut self, password: Option<&str>) -> Result<(), RoomError> {
        match password {
            None => {
                self.password = None;
                Ok(())
            }
            Some(p) if (PASSWORD_MIN..=PASSWORD_MAX).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()) => {
                self.password = Some(p.to_string());
                Ok(())
            }
            Some(_) => Err(RoomError::BadPassword),
        }
    }

    pub fn check_password(&self, supplied: Option<&str>) -> bool {
        match (&self.password, supplied) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(expected), Some(actual)) => expected == actual,
        }
    }

    pub fn lock(&mut self) {
        self.locked = true;
    }

    pub fn unlock(&mut self) {
        self.locked = false;
    }

    pub fn ban(&mut self, device_id: &str) {
        self.banned.insert(device_id.to_string());
    }

    pub fn unban(&mut self, device_id: &str) {
        self.banned.remove(device_id);
    }

    pub fn is_banned(&self, device_id: &str) -> bool {
        self.banned.contains(device_id)
    }

    /// 邀请文案，可直接写进剪贴板。
    pub fn invite_text(&self) -> String {
        match &self.password {
            Some(p) => format!("来我的 Minecraft 世界玩吧！房间号：{}  密码：{}", self.code, p),
            None => format!("来我的 Minecraft 世界玩吧！房间号：{}", self.code),
        }
    }
}

impl fmt::Display for Room {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code)
    }
}

/// 房间管理错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomError {
    BadPassword,
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoomError::BadPassword => f.write_str("房间密码必须是 4–16 位字母或数字"),
        }
    }
}

impl std::error::Error for RoomError {}

/// 计算 `SHA-256(房间号)`。
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// 十六进制编码（不引入额外依赖）。
pub fn hex(bytes: &[u8]) -> String {
    const TABLE: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(TABLE[(b >> 4) as usize] as char);
        out.push(TABLE[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphabet_excludes_confusing_chars() {
        for c in "0O1IL".chars() {
            assert!(!ALPHABET.contains(&(c as u8)), "{c} 不应出现在字符集里");
        }
        assert_eq!(ALPHABET.len(), 31);
    }

    #[test]
    fn generate_and_normalize() {
        for _ in 0..256 {
            let room = Room::generate();
            assert_eq!(room.code.len(), CODE_LEN);
            assert_eq!(Room::normalize_code(&room.code), Some(room.code.clone()));
            assert_eq!(room.lobby_key(), hex(&sha256(room.code.as_bytes())));
            assert_eq!(room.lobby_key().len(), 64);
        }
    }

    #[test]
    fn tolerant_input() {
        assert_eq!(Room::normalize_code("ab-cd ef9j"), Some("ABCDEF9J".into()));
        assert_eq!(Room::normalize_code("ABC0DEF9"), None); // 0 非法
        assert_eq!(Room::normalize_code("ABC"), None);
    }

    #[test]
    fn password_and_lock() {
        let mut room = Room::generate();
        assert!(room.check_password(None));
        assert!(room.set_password(Some("abc")).is_err());
        room.set_password(Some("pass1234")).unwrap();
        assert!(!room.check_password(None));
        assert!(room.check_password(Some("pass1234")));
        room.lock();
        assert!(room.locked);
        room.ban("device-1");
        assert!(room.is_banned("device-1"));
        room.unban("device-1");
        assert!(!room.is_banned("device-1"));
    }
}
