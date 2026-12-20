//! Mock 传输后端：凭据未到位时的完整可运行替身。
//!
//! 用「进程内注册表 + 临时目录里的 Lobby 文件」模拟 EOS Lobby，
//! 用本机环回 TCP 连接模拟 P2P 隧道。因此：
//!
//! - 同一个进程内开房 / 加入：走内存注册表；
//! - **同一台机器上两个 bridge 进程**之间也能互通：走 `{temp}/enderlink-bridge/lobbies/` 下的文件；
//! - 隧道里跑的是真实 TCP 字节流，握手、代理转发、状态机都能完整联调。
//!
//! 它不跨机器，也不做 NAT 打洞；这两件事由真实 EOS 后端负责。

use super::{Announcement, BoxedDuplex, HostHandle, PeerInfo, Transport, TransportError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::TIMEOUT;

static NEXT_DEVICE: AtomicU64 = AtomicU64::new(1);

fn next_device() -> String {
    format!("mock-{:08x}", NEXT_DEVICE.fetch_add(1, Ordering::Relaxed))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LobbyRecord {
    addr: String,
    version: String,
    has_password: bool,
}

fn registry() -> &'static Mutex<HashMap<String, LobbyRecord>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, LobbyRecord>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lobby_dir() -> PathBuf {
    std::env::temp_dir().join("enderlink-bridge").join("lobbies")
}

fn lobby_path(key: &str) -> PathBuf {
    lobby_dir().join(format!("{key}.json"))
}

fn lookup(key: &str) -> Option<LobbyRecord> {
    if let Some(record) = registry().lock().unwrap().get(key).cloned() {
        return Some(record);
    }
    let text = fs::read_to_string(lobby_path(key)).ok()?;
    serde_json::from_str(&text).ok()
}

/// 进程内 / 单机环回的传输后端。
pub struct MockTransport;

impl MockTransport {
    pub fn new() -> MockTransport {
        MockTransport
    }
}

impl Default for MockTransport {
    fn default() -> Self {
        MockTransport::new()
    }
}

impl Transport for MockTransport {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn host(&self, announcement: &Announcement) -> Result<Box<dyn HostHandle>, TransportError> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;

        let record = LobbyRecord {
            addr: addr.to_string(),
            version: announcement.version.clone(),
            has_password: announcement.has_password,
        };

        registry()
            .lock()
            .unwrap()
            .insert(announcement.lobby_key.clone(), record.clone());

        // 让同机的另一个进程也能发现这个房间。
        if let Err(e) = fs::create_dir_all(lobby_dir()) {
            crate::logging::warn("Mock", &format!("无法创建 Lobby 目录：{e}"));
        } else if let Err(e) = fs::write(
            lobby_path(&announcement.lobby_key),
            serde_json::to_string(&record).unwrap(),
        ) {
            crate::logging::warn("Mock", &format!("无法写入 Lobby 文件：{e}"));
        }

        Ok(Box::new(MockHost {
            listener,
            key: announcement.lobby_key.clone(),
        }))
    }

    fn join(&self, lobby_key: &str, timeout: Duration) -> Result<(PeerInfo, BoxedDuplex), TransportError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(record) = lookup(lobby_key) {
                if let Ok(addr) = SocketAddr::from_str(&record.addr) {
                    match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
                        Ok(stream) => {
                            configure_stream(&stream)?;
                            return Ok((
                                PeerInfo { device_id: next_device() },
                                Box::new(stream) as BoxedDuplex,
                            ));
                        }
                        Err(e) => {
                            // 文件可能是上一次运行留下的陈旧记录。
                            crate::logging::warn("Mock", &format!("Lobby 地址 {} 不可达：{e}", record.addr));
                        }
                    }
                }
            }

            if Instant::now() >= deadline {
                return Err(TransportError::NotFound);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn configure_stream(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_nonblocking(false)?;
    Ok(())
}

struct MockHost {
    listener: TcpListener,
    key: String,
}

impl HostHandle for MockHost {
    fn accept(&mut self) -> Result<Option<(PeerInfo, BoxedDuplex)>, TransportError> {
        match self.listener.accept() {
            Ok((stream, _)) => {
                configure_stream(&stream)?;
                Ok(Some((PeerInfo { device_id: next_device() }, Box::new(stream))))
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(TransportError::Io(e)),
        }
    }

    fn close(&mut self) {
        registry().lock().unwrap().remove(&self.key);
        let _ = fs::remove_file(lobby_path(&self.key));
    }
}

impl Drop for MockHost {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handshake::{read_message, write_message, Handshake};
    use std::io::{Read, Write};

    #[test]
    fn host_join_and_bytes() {
        let transport = MockTransport::new();
        let ann = Announcement {
            lobby_key: "test-key-host-join".into(),
            version: crate::PROTOCOL_VERSION.into(),
            has_password: false,
            room_code: "ABCD2345".into(),
        };
        let mut host = transport.host(&ann).unwrap();

        // 在独立线程里加入，避免 host.accept 与 join 死锁（本例其实非阻塞，无妨）。
        let key = ann.lobby_key.clone();
        let joiner = std::thread::spawn(move || {
            let (_, mut tunnel) = MockTransport::new().join(&key, Duration::from_secs(3)).unwrap();
            let hs = Handshake::new("ABCD2345", "Alex", None, "uuid", "device");
            write_message(&mut tunnel, &hs).unwrap();
            let mut buf = [0u8; 2];
            tunnel.read_exact(&mut buf).unwrap();
            assert_eq!(&buf, b"OK");
        });

        let mut guest = None;
        for _ in 0..100 {
            if let Some(pair) = host.accept().unwrap() {
                guest = Some(pair);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (_, mut tunnel) = guest.expect("应接受到一条隧道");
        let hs: Handshake = read_message(&mut tunnel).unwrap();
        assert_eq!(hs.room_code, "ABCD2345");
        tunnel.write_all(b"OK").unwrap();
        tunnel.flush().unwrap();

        joiner.join().unwrap();
        host.close();
    }

    #[test]
    fn missing_lobby_times_out() {
        let result = MockTransport::new().join("definitely-not-exists", Duration::from_millis(120));
        assert!(matches!(result, Err(TransportError::NotFound)));
    }
}
