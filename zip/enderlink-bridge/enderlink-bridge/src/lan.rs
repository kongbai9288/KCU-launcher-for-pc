//! Minecraft 局域网世界的呈现：UDP 组播扫描 + 伪造局域网公告。
//!
//! EnderLink 靠 javaagent hook Netty 把世界塞进游戏；这里改用陶瓦那种
//! **纯网络层做法**，不注入游戏、不挑 MC 版本：
//!
//! - 房主端监听 `224.0.2.60:4445`，读游戏自己广播的 `[MOTD]…[/MOTD][AD]端口[/AD]`，
//!   找到本机「对局域网开放」的端口；
//! - 加入端在本地起一个 TCP 代理，并循环广播伪造的局域网公告，
//!   游戏「多人游戏 → 局域网」列表里就会出现这个世界，双击即可加入。

use crate::{BRIDGE_MOTD, TERRACOTTA_MOTD};
use socket2::{Domain, SockAddr, Socket, Type};
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Minecraft 局域网发现组播地址与端口。
pub const MULTICAST_V4: Ipv4Addr = Ipv4Addr::new(224, 0, 2, 60);
pub const MULTICAST_PORT: u16 = 4445;

/// 构造一条局域网公告。
pub fn announcement(motd: &str, port: u16) -> String {
    format!("[MOTD]{motd}[/MOTD][AD]{port}[/AD]")
}

/// 解析局域网公告，返回 `(MOTD, 端口)`。格式非法返回 `None`。
pub fn parse_announcement(data: &[u8]) -> Option<(String, u16)> {
    let text = String::from_utf8_lossy(data);
    let motd_begin = text.find("[MOTD]")? + "[MOTD]".len();
    let motd_end = text.find("[/MOTD]")?;
    if motd_end < motd_begin {
        return None;
    }
    let motd = text.get(motd_begin..motd_end)?.to_string();

    let ad_begin = text.find("[AD]")? + "[AD]".len();
    let ad_end = text.find("[/AD]")?;
    if ad_end < ad_begin {
        return None;
    }
    let port = text.get(ad_begin..ad_end)?.parse::<u16>().ok()?;
    Some((motd, port))
}

fn is_own_motd(motd: &str) -> bool {
    motd == BRIDGE_MOTD || motd == TERRACOTTA_MOTD
}

/// 房主端扫描器：持续维护本机已开放的 MC 局域网端口列表（5 秒未刷新即过期）。
pub struct LanScanner {
    ports: Arc<std::sync::Mutex<Vec<u16>>>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LanScanner {
    pub fn spawn(cancel: Arc<AtomicBool>) -> io::Result<LanScanner> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, None)?;
        socket.set_reuse_address(true)?;
        socket.bind(&SockAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MULTICAST_PORT)))?;
        socket.join_multicast_v4(&MULTICAST_V4, &Ipv4Addr::UNSPECIFIED)?;
        socket.set_read_timeout(Some(Duration::from_millis(500)))?;
        let udp: UdpSocket = socket.into();

        let ports = Arc::new(std::sync::Mutex::new(Vec::<u16>::new()));
        let ports_clone = Arc::clone(&ports);
        let cancel_clone = Arc::clone(&cancel);

        let thread = thread::spawn(move || {
            let mut seen: Vec<(u16, Instant)> = Vec::new();
            let mut buf = [0u8; 8192];
            while !cancel_clone.load(Ordering::Relaxed) {
                let now = Instant::now();
                seen.retain(|(_, t)| now.duration_since(*t) < Duration::from_secs(5));

                if let Ok((len, _)) = udp.recv_from(&mut buf) {
                    if let Some((motd, port)) = parse_announcement(&buf[..len]) {
                        // 过滤掉自己和陶瓦发出的假世界，避免把代理当成真实 MC 服务器。
                        if is_own_motd(&motd) {
                            continue;
                        }
                        seen.retain(|(p, _)| *p != port);
                        seen.push((port, Instant::now()));
                        let snapshot: Vec<u16> = seen.iter().map(|(p, _)| *p).collect();
                        *ports_clone.lock().unwrap() = snapshot;
                    }
                }
            }
        });

        Ok(LanScanner {
            ports,
            cancel,
            thread: Some(thread),
        })
    }

    pub fn ports(&self) -> Vec<u16> {
        self.ports.lock().unwrap().clone()
    }
}

impl Drop for LanScanner {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 加入端公告器：每 1.5 秒向组播地址广播一次伪造的局域网世界。
pub struct LanBeacon {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LanBeacon {
    pub fn spawn(port: u16, motd: &'static str, cancel: Arc<AtomicBool>) -> io::Result<LanBeacon> {
        let socket = UdpSocket::bind(("0.0.0.0", 0))?;
        socket.set_broadcast(true)?;
        socket.set_multicast_ttl_v4(4)?;
        socket.set_multicast_loop_v4(true)?;
        let message = announcement(motd, port);
        let target = SocketAddrV4::new(MULTICAST_V4, MULTICAST_PORT);
        let cancel_clone = Arc::clone(&cancel);

        let thread = thread::spawn(move || {
            while !cancel_clone.load(Ordering::Relaxed) {
                let _ = socket.send_to(message.as_bytes(), target);
                std::thread::sleep(Duration::from_millis(1500));
            }
        });

        Ok(LanBeacon {
            cancel,
            thread: Some(thread),
        })
    }
}

impl Drop for LanBeacon {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announcement_roundtrip() {
        let msg = announcement("§6测试世界", 25565);
        let (motd, port) = parse_announcement(msg.as_bytes()).unwrap();
        assert_eq!(motd, "§6测试世界");
        assert_eq!(port, 25565);
    }

    #[test]
    fn malformed_is_rejected() {
        assert!(parse_announcement(b"[MOTD]a[/MOTD]").is_none());
        assert!(parse_announcement(b"[MOTD]a[/MOTD][AD]not-a-port[/AD]").is_none());
    }

    #[test]
    fn own_motd_filtered() {
        assert!(is_own_motd(BRIDGE_MOTD));
        assert!(is_own_motd(TERRACOTTA_MOTD));
        assert!(!is_own_motd("A Minecraft Server"));
    }
}
