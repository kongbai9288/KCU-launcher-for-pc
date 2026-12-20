//! 陶瓦兼容的本地 HTTP 服务：只监听 `127.0.0.1`，端口由系统随机分配，全部 GET，无鉴权、无 CORS。
//!
//! 端点与 `https://burningtnt.github.io/Terracotta/http-api/` 一致：
//! `/meta`、`/state`、`/state/ide`、`/state/scanning`、`/state/guesting`、
//! `/log`、`/panic`、`/`。另提供一组 `/room/*` 扩展端点用于密码 / 锁定 / 封禁。

use crate::controller::Controller;
use crate::{logging, meta};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// HTTP 响应。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
}

impl Response {
    fn json(value: serde_json::Value) -> Response {
        Response {
            status: 200,
            content_type: "application/json; charset=utf-8",
            body: value.to_string(),
        }
    }

    fn ok() -> Response {
        Response {
            status: 200,
            content_type: "text/plain; charset=utf-8",
            body: String::new(),
        }
    }

    fn text(body: String) -> Response {
        Response {
            status: 200,
            content_type: "text/plain; charset=utf-8",
            body,
        }
    }

    fn bad_request(message: &str) -> Response {
        Response {
            status: 400,
            content_type: "text/plain; charset=utf-8",
            body: message.to_string(),
        }
    }

    fn not_found() -> Response {
        Response {
            status: 404,
            content_type: "text/plain; charset=utf-8",
            body: "Not Found".to_string(),
        }
    }

    fn reason(&self) -> &'static str {
        match self.status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Internal Server Error",
        }
    }
}

/// 把路由逻辑抽成纯函数，便于单元测试与直接内嵌调用。
pub fn route(
    controller: &Arc<Controller>,
    method: &str,
    target: &str,
    shutdown: &Arc<AtomicBool>,
) -> Response {
    if method != "GET" {
        return Response {
            status: 405,
            content_type: "text/plain; charset=utf-8",
            body: "Only GET is supported".into(),
        };
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    let pairs = parse_query(query);
    let param = |key: &str| -> Option<&str> {
        pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };

    match path {
        "/meta" => Response::json(meta::meta_json(controller.transport_name())),
        "/state" => Response::json(controller.state_json()),

        "/state/ide" => {
            controller.reset();
            Response::ok()
        }

        "/state/scanning" => {
            // 非 waiting 时 controller 内部静默忽略，仍返回 200（陶瓦行为）。
            controller.host(
                param("room").map(|s| s.to_string()),
                param("player").map(|s| s.to_string()),
                param("password").map(|s| s.to_string()),
            );
            Response::ok()
        }

        "/state/guesting" => {
            let room = param("room").unwrap_or("");
            match controller.join(
                room,
                param("player").map(|s| s.to_string()),
                param("password").map(|s| s.to_string()),
            ) {
                Ok(()) => Response::ok(),
                Err(e) => Response::bad_request(&e.to_string()),
            }
        }

        "/log" => {
            if param("fetch") == Some("true") {
                Response::text(logging::snapshot())
            } else {
                Response {
                    status: 204,
                    content_type: "text/plain; charset=utf-8",
                    body: String::new(),
                }
            }
        }

        "/panic" => {
            if param("peaceful") == Some("true") {
                logging::info("HTTP", "收到优雅退出请求");
                shutdown.store(true, Ordering::Relaxed);
                Response::ok()
            } else {
                logging::error("HTTP", "收到非 peaceful panic 请求，按陶瓦语义以退出码 1 终止");
                std::process::exit(1);
            }
        }

        "/" => Response {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: index_html(controller),
        },

        // ---- 扩展端点（陶瓦没有，启动器可选使用）----
        "/room/code" => Response::json(serde_json::json!({ "room": controller.room_code() })),
        "/room/password" => match controller.set_room_password(param("value")) {
            Ok(()) => Response::ok(),
            Err(e) => Response::bad_request(&e.to_string()),
        },
        "/room/lock" => match controller.set_room_locked(param("value") == Some("1") || param("value") == Some("true")) {
            Ok(()) => Response::ok(),
            Err(e) => Response::bad_request(&e.to_string()),
        },
        "/room/ban" => match param("device_id") {
            Some(id) => match controller.ban(id) {
                Ok(()) => Response::ok(),
                Err(e) => Response::bad_request(&e.to_string()),
            },
            None => Response::bad_request("缺少 device_id"),
        },
        "/room/unban" => match param("device_id") {
            Some(id) => match controller.unban(id) {
                Ok(()) => Response::ok(),
                Err(e) => Response::bad_request(&e.to_string()),
            },
            None => Response::bad_request("缺少 device_id"),
        },

        _ => Response::not_found(),
    }
}

fn index_html(controller: &Arc<Controller>) -> String {
    let state = controller.state_json().to_string();
    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<title>EnderLink Bridge</title><meta http-equiv="refresh" content="3">
<style>body{{font:14px/1.6 system-ui,sans-serif;max-width:760px;margin:40px auto;color:#222}}
code{{background:#f4f4f4;padding:2px 6px;border-radius:4px}}pre{{background:#f4f4f4;padding:16px;overflow:auto}}</style>
</head><body><h1>EnderLink Bridge</h1>
<p>传输后端：<code>{}</code> ｜ 对外接口：陶瓦联机兼容 HTTP API</p>
<h2>当前状态</h2><pre>{}</pre>
<h2>接口</h2><ul>
<li><code>GET /state/scanning?player=Steve</code> 开房</li>
<li><code>GET /state/guesting?room=ABCDEFGH&amp;player=Alex</code> 加入</li>
<li><code>GET /state/ide</code> 返回待机</li>
<li><code>GET /panic?peaceful=true</code> 退出</li>
</ul></body></html>"#,
        controller.transport_name(),
        state
    )
}

/// 解析 query，支持重复参数（`public_nodes` 可多次出现）与百分号编码。
pub fn parse_query(query: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = match part.split_once('=') {
            Some((k, v)) => (k, v),
            None => (part, ""),
        };
        out.push((percent_decode(key), percent_decode(value)));
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = hex_value(bytes[i + 1]);
                let lo = hex_value(bytes[i + 2]);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 本地 HTTP 服务。
pub struct HttpServer {
    listener: TcpListener,
    pub port: u16,
    controller: Arc<Controller>,
    shutdown: Arc<AtomicBool>,
}

impl HttpServer {
    /// 绑定 `127.0.0.1:0`，返回实际端口。
    pub fn bind(controller: Arc<Controller>, shutdown: Arc<AtomicBool>) -> io::Result<HttpServer> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        Ok(HttpServer {
            listener,
            port,
            controller,
            shutdown,
        })
    }

    /// 阻塞运行 accept 循环，直到 `shutdown` 被置位。
    pub fn run(self) {
        logging::info("HTTP", &format!("本地 HTTP 服务已启动：http://127.0.0.1:{}/", self.port));
        while !self.shutdown.load(Ordering::Relaxed) {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let controller = Arc::clone(&self.controller);
                    let shutdown = Arc::clone(&self.shutdown);
                    thread::spawn(move || {
                        if let Err(e) = handle_connection(stream, controller, shutdown) {
                            logging::warn("HTTP", &format!("连接处理失败：{e}"));
                        }
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    logging::error("HTTP", &format!("accept 失败：{e}"));
                    break;
                }
            }
        }
        logging::info("HTTP", "本地 HTTP 服务已停止");
    }
}

fn handle_connection(
    mut stream: TcpStream,
    controller: Arc<Controller>,
    shutdown: Arc<AtomicBool>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let (method, target) = {
        let clone = stream.try_clone()?;
        let mut reader = BufReader::new(clone);
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("/").to_string();
        // 消费请求头直到空行（GET 无 body）。
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header == "\r\n" || header == "\n" {
                break;
            }
        }
        (method, target)
    };

    let response = route(&controller, &method, &target, &shutdown);
    write_response(&mut stream, &response)
}

fn write_response(stream: &mut TcpStream, response: &Response) -> io::Result<()> {
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        response.status,
        response.reason(),
        response.content_type,
        response.body.as_bytes().len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}

/// 给 Rust 启动器用的极简 HTTP GET 客户端（只访问本机回环，不需要额外依赖）。
///
/// ```no_run
/// # use enderlink_bridge::http::client_get;
/// let (status, body) = client_get(13448, "/state").unwrap();
/// println!("{status} {body}");
/// ```
pub fn client_get(port: u16, path: &str) -> io::Result<(u16, String)> {
    use std::net::SocketAddr;

    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_secs(3),
    )?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .unwrap_or(0);
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let body = String::from_utf8_lossy(&raw[split..]).into_owned();
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_decoding() {
        let pairs = parse_query("room=ABCD2345&player=%E5%8F%B2%E8%92%82%E5%A4%AB&public_nodes=a&public_nodes=b");
        assert_eq!(pairs[0], ("room".into(), "ABCD2345".into()));
        assert_eq!(pairs[1], ("player".into(), "史蒂夫".into()));
        assert_eq!(pairs.len(), 4);
    }

    #[test]
    fn plus_is_space() {
        assert_eq!(parse_query("player=Steve+Alex")[0].1, "Steve Alex");
    }
}
