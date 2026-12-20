//! 启动器集成示例：按「集成陶瓦联机」的方式拉起本程序并驱动开房 / 加入。
//!
//! ```bash
//! cargo build --release
//! BRIDGE_BIN=./target/release/enderlink-bridge cargo run --example launcher
//! ```
//!
//! 关键点：启动器侧的代码与集成陶瓦时**完全一样** —— `程序 --hmcl <file>`，
//! 等端口文件，然后 GET 本地 HTTP API。区别只在底层传输后端。

use enderlink_bridge::http::client_get;
use std::env;
use std::error::Error;
use std::fs;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

fn wait_for_port_file(path: &std::path::Path) -> Result<u16, Box<dyn Error>> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(port) = value.get("port").and_then(|p| p.as_u64()) {
                    return Ok(port as u16);
                }
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("等待端口文件超时".into())
}

fn main() -> Result<(), Box<dyn Error>> {
    let binary = env::var("BRIDGE_BIN").unwrap_or_else(|_| "./target/debug/enderlink-bridge".into());
    let port_file = env::temp_dir().join("my-launcher-terracotta.port");
    let _ = fs::remove_file(&port_file);

    // 1. 拉起联机进程（与 HMCL 拉起 terracotta --hmcl 一模一样）
    let mut child = Command::new(&binary)
        .arg("--hmcl")
        .arg(&port_file)
        .spawn()?;

    // 2. 等端口回写文件
    let port = wait_for_port_file(&port_file)?;
    println!("联机服务端口：{port}");

    // 3. （可选）读 /meta 展示版本
    let (status, body) = client_get(port, "/meta")?;
    println!("GET /meta -> {status} {body}");

    // 4. 开房：与陶瓦接口同形
    client_get(port, "/state/scanning?player=Steve")?;

    // 5. 轮询 /state，index 增大才处理（陶瓦建议 UI 活跃 500ms / 后台 15s）
    let mut last_index = 0u64;
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let (_, body) = client_get(port, "/state")?;
        let state: serde_json::Value = serde_json::from_str(&body)?;
        let index = state["index"].as_u64().unwrap_or(0);
        if index > last_index {
            last_index = index;
            println!("state: {body}");
            if state["state"] == "host-ok" {
                println!(">>> 房间码：{}（发给朋友即可）", state["room"]);
                break;
            }
            if state["state"] == "exception" {
                println!(">>> 进入异常状态，调用 /state/ide 返回待机");
                break;
            }
        }
        thread::sleep(Duration::from_millis(500));
    }

    // 6. 返回待机 / 退出
    client_get(port, "/state/ide")?;
    client_get(port, "/panic?peaceful=true")?;
    let _ = child.wait();
    Ok(())
}
