//! HTTP API 兼容性测试：字段、状态码、index 语义，以及真实 TCP 服务往返。

use enderlink_bridge::controller::{AppStateView, Controller, ControllerConfig};
use enderlink_bridge::http::{self, HttpServer};
use enderlink_bridge::transport::mock::MockTransport;
use enderlink_bridge::transport::Transport;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn config(name: &str, mc_port: Option<u16>) -> ControllerConfig {
    ControllerConfig {
        mc_port_override: mc_port,
        data_dir: std::env::temp_dir().join(format!("enderlink-bridge-http-{}-{name}", std::process::id())),
        default_room_code: Some("WXYZ2345".into()),
    }
}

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

#[test]
fn routes_match_terracotta_contract() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();

    let transport: Arc<dyn Transport> = Arc::new(MockTransport::new());
    let controller = Controller::new(transport, config("routes", Some(port)));
    let shutdown = Arc::new(AtomicBool::new(false));

    // waiting
    let response = http::route(&controller, "GET", "/state", &shutdown);
    let state: serde_json::Value = serde_json::from_str(&response.body).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(state["state"], "waiting");
    assert_eq!(state["index"], 1);

    // meta 字段
    let meta: serde_json::Value =
        serde_json::from_str(&http::route(&controller, "GET", "/meta", &shutdown).body).unwrap();
    for key in ["version", "compile_timestamp", "easytier_version", "yggdrasil_port", "target_tuple", "target_arch", "target_os"] {
        assert!(meta.get(key).is_some(), "/meta 缺少字段 {key}");
    }
    assert_eq!(meta["backend"], "mock");

    // 开房
    assert_eq!(http::route(&controller, "GET", "/state/scanning?player=Steve", &shutdown).status, 200);
    assert!(wait_until(
        || matches!(controller.state().view, AppStateView::HostOk { .. }),
        Duration::from_secs(10)
    ));
    let host_state: serde_json::Value =
        serde_json::from_str(&http::route(&controller, "GET", "/state", &shutdown).body).unwrap();
    assert_eq!(host_state["state"], "host-ok");
    assert_eq!(host_state["room"], "WXYZ2345");
    assert_eq!(host_state["profiles"][0]["kind"], "HOST");
    assert_eq!(host_state["profiles"][0]["name"], "Steve");
    assert!(host_state["index"].as_u64().unwrap() > 1);

    // 扩展端点
    assert_eq!(http::route(&controller, "GET", "/room/password?value=pass1234", &shutdown).status, 200);
    assert_eq!(http::route(&controller, "GET", "/room/lock?value=1", &shutdown).status, 200);
    assert_eq!(http::route(&controller, "GET", "/room/code", &shutdown).body.contains("WXYZ2345"), true);

    // 非法房间码 -> 400
    assert_eq!(
        http::route(&controller, "GET", "/state/guesting?room=BAD", &shutdown).status,
        400
    );

    // ide 回到 waiting，且 index 递增
    let before = controller.state().index;
    assert_eq!(http::route(&controller, "GET", "/state/ide", &shutdown).status, 200);
    assert_eq!(controller.state().view, AppStateView::Waiting);
    assert!(controller.state().index > before);

    // 非 GET -> 405，未知路径 -> 404，无 CORS 由服务器层保证
    assert_eq!(http::route(&controller, "POST", "/state", &shutdown).status, 405);
    assert_eq!(http::route(&controller, "GET", "/not-exist", &shutdown).status, 404);

    controller.reset();
    drop(listener);
}

#[test]
fn real_http_server_roundtrip() {
    let transport: Arc<dyn Transport> = Arc::new(MockTransport::new());
    let controller = Controller::new(transport, config("server", None));
    let shutdown = Arc::new(AtomicBool::new(false));

    let server = HttpServer::bind(Arc::clone(&controller), Arc::clone(&shutdown)).unwrap();
    let port = server.port;
    let handle = thread::spawn(move || server.run());

    let (status, body) = http::client_get(port, "/meta").unwrap();
    assert_eq!(status, 200);
    assert!(body.contains("\"version\""));

    let (status, body) = http::client_get(port, "/state").unwrap();
    assert_eq!(status, 200);
    assert!(body.contains("\"waiting\""));

    let (status, _) = http::client_get(port, "/state/guesting?room=BAD").unwrap();
    assert_eq!(status, 400);

    let (status, _) = http::client_get(port, "/panic?peaceful=true").unwrap();
    assert_eq!(status, 200);

    assert!(wait_until(|| shutdown.load(Ordering::Relaxed), Duration::from_secs(3)));
    handle.join().unwrap();
    controller.reset();
}
