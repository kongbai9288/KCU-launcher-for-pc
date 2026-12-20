//! TCP 双向代理：把 P2P 隧道接到本机 MC 服务器 / 本机游戏客户端。
//!
//! 沿用 EnderLink 的规则：**每条 TCP 连接占一条独立隧道（channel）**，
//! 房主侧把隧道接到 `127.0.0.1:MC端口`，加入侧把本地监听端口接到隧道。
//! 数据传输全程不经过 Java，也不解析 Minecraft 协议。

use crate::handshake::{read_message, write_message, Handshake, HandshakeReply, RejectReason};
use crate::lan::LanBeacon;
use crate::transport::{BoxedDuplex, Transport};
use crate::{BRIDGE_MOTD, TIMEOUT};
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// 在两条隧道/套接字之间双向搬运字节，任一端关闭即整体结束。
pub fn pump(mut a: BoxedDuplex, mut b: BoxedDuplex) {
    let mut a2 = match a.clone_duplex() {
        Ok(v) => v,
        Err(e) => {
            crate::logging::warn("Proxy", &format!("无法复制隧道句柄：{e}"));
            return;
        }
    };
    let mut b2 = match b.clone_duplex() {
        Ok(v) => v,
        Err(e) => {
            crate::logging::warn("Proxy", &format!("无法复制隧道句柄：{e}"));
            return;
        }
    };

    // 方向一：a -> b
    let forward = thread::spawn(move || {
        let _ = io::copy(&mut a, &mut b2);
        let _ = b2.shutdown();
        let _ = a.shutdown();
    });

    // 方向二：b -> a（在当前线程跑，避免多占一个线程）
    let _ = io::copy(&mut b, &mut a2);
    let _ = a2.shutdown();
    let _ = b.shutdown();
    let _ = forward.join();
}

fn configure(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(())
}

/// 房主侧：一条已通过握手的隧道 → 本机 Minecraft 集成服务器。
pub fn forward_guest_to_mc(mc_port: u16, tunnel: BoxedDuplex) {
    match TcpStream::connect(("127.0.0.1", mc_port)) {
        Ok(stream) => {
            if let Err(e) = configure(&stream) {
                crate::logging::warn("Proxy", &format!("配置 MC 连接失败：{e}"));
                return;
            }
            pump(Box::new(stream), tunnel);
        }
        Err(e) => crate::logging::warn("Proxy", &format!("连接本机 MC 服务器 {mc_port} 失败：{e}")),
    }
}

/// 加入侧端点：本地 TCP 监听 + 局域网公告，游戏每开一条连接就建一条新隧道。
pub struct GuestEndpoint {
    pub port: u16,
    cancel: Arc<AtomicBool>,
    beacon: Option<LanBeacon>,
    thread: Option<JoinHandle<()>>,
}

impl GuestEndpoint {
    /// 启动本地代理。`on_error` 用于把隧道异常反馈给状态机。
    pub fn spawn(
        transport: Arc<dyn Transport>,
        lobby_key: String,
        handshake: Handshake,
        cancel: Arc<AtomicBool>,
        on_error: Arc<dyn Fn(String) + Send + Sync>,
    ) -> io::Result<GuestEndpoint> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();

        let beacon = LanBeacon::spawn(port, BRIDGE_MOTD, Arc::clone(&cancel))?;
        let cancel_clone = Arc::clone(&cancel);

        let thread = thread::spawn(move || {
            while !cancel_clone.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let transport = Arc::clone(&transport);
                        let key = lobby_key.clone();
                        let hs = handshake.clone();
                        let on_error = Arc::clone(&on_error);
                        thread::spawn(move || {
                            if let Err(e) = handle_connection(transport, &key, &hs, stream) {
                                on_error(e.to_string());
                            }
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(e) => {
                        on_error(format!("本地代理监听异常：{e}"));
                        break;
                    }
                }
            }
        });

        Ok(GuestEndpoint {
            port,
            cancel,
            beacon: Some(beacon),
            thread: Some(thread),
        })
    }

    /// 展示给加入方的直连地址（与陶瓦 `guest-ok.url` 规则一致）。
    pub fn url(&self) -> String {
        if self.port == 25565 {
            "127.0.0.1".to_string()
        } else {
            format!("127.0.0.1:{}", self.port)
        }
    }
}

impl Drop for GuestEndpoint {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // 先停公告，再收监听线程。
        self.beacon.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn handle_connection(
    transport: Arc<dyn Transport>,
    lobby_key: &str,
    handshake: &Handshake,
    stream: TcpStream,
) -> io::Result<()> {
    configure(&stream)?;

    let (_, mut tunnel) = transport
        .join(lobby_key, Duration::from_secs(15))
        .map_err(|e| io::Error::new(io::ErrorKind::NotConnected, e.to_string()))?;

    write_message(&mut tunnel, handshake)?;
    let reply: HandshakeReply = read_message(&mut tunnel)?;
    if !reply.accepted {
        let reason = reply
            .reason
            .as_deref()
            .and_then(RejectReason::from_code)
            .map(|r| r.display())
            .unwrap_or("未知原因");
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("房主拒绝加入：{reason}"),
        ));
    }

    pump(Box::new(stream), tunnel);
    Ok(())
}
