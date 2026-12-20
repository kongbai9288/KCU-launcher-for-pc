//! 端到端：Mock 传输后端下，房主开房 → 加入方加入 → 游戏连接经 EOS 式隧道转发到本机 MC 端口。

use enderlink_bridge::controller::{AppStateView, Controller, ControllerConfig};
use enderlink_bridge::transport::mock::MockTransport;
use enderlink_bridge::transport::Transport;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn wait_until<F: Fn() -> bool>(predicate: F, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if predicate() {
            return true;
        }
        thread::sleep(Duration::from_millis(30));
    }
    false
}

fn test_data_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("enderlink-bridge-e2e-{}-{name}", std::process::id()))
}

#[test]
fn host_guest_proxy_end_to_end() {
    // 一个假的「对局域网开放的 MC 服务器」：收到什么就回什么。
    let mc = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mc_port = mc.local_addr().unwrap().port();
    mc.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);
    let mc_thread = thread::spawn(move || {
        while !stop_clone.load(Ordering::Relaxed) {
            match mc.accept() {
                Ok((mut stream, _)) => {
                    thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut buf = [0u8; 1024];
                        loop {
                            match stream.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => {
                                    if stream.write_all(&buf[..n]).is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
    });

    let host_transport: Arc<dyn Transport> = Arc::new(MockTransport::new());
    let guest_transport: Arc<dyn Transport> = Arc::new(MockTransport::new());

    let host = Controller::new(
        Arc::clone(&host_transport),
        ControllerConfig {
            mc_port_override: Some(mc_port),
            data_dir: test_data_dir("host"),
            default_room_code: Some("ABCD2345".into()),
        },
    );
    let guest = Controller::new(
        Arc::clone(&guest_transport),
        ControllerConfig {
            mc_port_override: None,
            data_dir: test_data_dir("guest"),
            default_room_code: None,
        },
    );

    // 1. 开房
    host.host(None, Some("房主".into()), None);
    assert!(
        wait_until(|| matches!(host.state().view, AppStateView::HostOk { .. }), Duration::from_secs(10)),
        "房主应进入 host-ok，实际状态：{:?}",
        host.state().view
    );
    let room = host.room_code().unwrap();
    assert_eq!(room.len(), 8);
    assert_eq!(room, "ABCD2345");

    // 2. 加入
    guest.join(&room, Some("好友".into()), None).unwrap();
    assert!(
        wait_until(|| matches!(guest.state().view, AppStateView::GuestOk { .. }), Duration::from_secs(15)),
        "加入方应进入 guest-ok，实际状态：{:?}",
        guest.state().view
    );

    // 3. 通过加入端本地代理连进去，验证字节经隧道转发到房主的 MC 端口并回声。
    let url = match guest.state().view {
        AppStateView::GuestOk { url, .. } => url,
        other => panic!("期望 guest-ok，得到 {other:?}"),
    };
    let port: u16 = url
        .split_once(':')
        .map(|(_, p)| p.parse().unwrap())
        .unwrap_or(25565);

    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
    stream.write_all(b"MCPING").unwrap();
    let mut buf = [0u8; 6];
    stream.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"MCPING");
    drop(stream);

    // 4. 状态机语义：index 单调递增，ide 后回到 waiting。
    assert!(host.state().index > 1);
    let guest_before = guest.state().index;
    guest.reset();
    assert_eq!(guest.state().view, AppStateView::Waiting);
    assert!(guest.state().index > guest_before);

    host.reset();
    assert_eq!(host.state().view, AppStateView::Waiting);

    stop.store(true, Ordering::Relaxed);
    let _ = mc_thread.join();
}

#[test]
fn wrong_password_is_rejected() {
    let mc = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mc_port = mc.local_addr().unwrap().port();
    mc.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);
    let mc_thread = thread::spawn(move || {
        while !stop_clone.load(Ordering::Relaxed) {
            match mc.accept() {
                Ok((stream, _)) => drop(stream),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
    });

    let transport: Arc<dyn Transport> = Arc::new(MockTransport::new());
    let host = Controller::new(
        Arc::clone(&transport),
        ControllerConfig {
            mc_port_override: Some(mc_port),
            data_dir: test_data_dir("pw-host"),
            default_room_code: Some("PQRS6789".into()),
        },
    );
    let guest = Controller::new(
        Arc::clone(&transport),
        ControllerConfig {
            mc_port_override: None,
            data_dir: test_data_dir("pw-guest"),
            default_room_code: None,
        },
    );

    host.host(None, None, Some("pass1234".into()));
    assert!(wait_until(|| matches!(host.state().view, AppStateView::HostOk { .. }), Duration::from_secs(10)));
    assert_eq!(host.room_code().as_deref(), Some("PQRS6789"));

    guest.join("PQRS6789", None, Some("wrong".into())).unwrap();
    assert!(
        wait_until(
            || matches!(guest.state().view, AppStateView::Exception { .. }),
            Duration::from_secs(15)
        ),
        "密码错误应进入 exception，实际：{:?}",
        guest.state().view
    );

    host.reset();
    guest.reset();
    stop.store(true, Ordering::Relaxed);
    let _ = mc_thread.join();
}
