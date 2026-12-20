//! 与陶瓦一致的 `terracotta.lock` 语义：数据目录里的 2 字节大端端口锁。
//!
//! 若已有实例在运行，新进程作为「附属进程」直接复用该端口（不再起 HTTP 服务），
//! 这与陶瓦的多实例行为一致，避免启动器重复拉起时端口错乱。

use std::fs;
use std::io;
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

/// 数据目录：macOS 放用户目录，其他平台放系统临时目录。
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("enderlink-bridge");
        }
    }
    std::env::temp_dir().join("enderlink-bridge")
}

pub fn lock_path() -> PathBuf {
    data_dir().join("terracotta.lock")
}

/// 读取已有锁文件里的端口（2 字节大端）。
pub fn existing_port() -> Option<u16> {
    let bytes = fs::read(lock_path()).ok()?;
    if bytes.len() < 2 {
        return None;
    }
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// 端口上是否已经有本程序在监听（简单 TCP 探活，不依赖 HTTP 实现）。
pub fn is_alive(port: u16) -> bool {
    TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(300),
    )
    .is_ok()
}

/// 锁文件持有者；Drop 时删除锁（仅当是自己创建的）。
pub struct LockGuard {
    path: PathBuf,
    owned: bool,
}

impl LockGuard {
    /// 写入当前端口并持有锁。
    pub fn acquire(port: u16) -> io::Result<LockGuard> {
        fs::create_dir_all(data_dir())?;
        let path = lock_path();
        fs::write(&path, port.to_be_bytes())?;
        Ok(LockGuard { path, owned: true })
    }

    /// 复用已有实例时构造一个「不拥有文件」的 guard。
    pub fn borrowed() -> LockGuard {
        LockGuard {
            path: lock_path(),
            owned: false,
        }
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if self.owned {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// 清理陈旧的锁文件（端口已不通）。
pub fn clean_stale() {
    if let Some(port) = existing_port() {
        if !is_alive(port) {
            let _ = fs::remove_file(lock_path());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn port_bytes_are_big_endian() {
        assert_eq!(13448u16.to_be_bytes().len(), 2);
        assert_eq!(u16::from_be_bytes([0x34, 0x88]), 13448);
    }
}
