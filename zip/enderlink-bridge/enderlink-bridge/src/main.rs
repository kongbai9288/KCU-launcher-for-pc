//! 入口：陶瓦式进程模型（`--hmcl` 端口回写 + `terracotta.lock` 复用已有实例）。

use enderlink_bridge::config::{self, LoadStatus};
use enderlink_bridge::controller::{Controller, ControllerConfig};
use enderlink_bridge::http::HttpServer;
use enderlink_bridge::transport::{self, Transport};
use enderlink_bridge::{lock, logging};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[derive(Default)]
struct Options {
    hmcl_file: Option<PathBuf>,
    hmcl2: bool,
    mc_port: Option<u16>,
    room_code: Option<String>,
    init_config: Option<PathBuf>,
    check_config: bool,
    import_credentials: Option<PathBuf>,
    eos_selftest: bool,
    help: bool,
}

fn main() {
    let options = parse_args();

    if options.help {
        print_help();
        return;
    }
    if let Some(source) = &options.import_credentials {
        import_credentials(source);
        return;
    }
    if options.check_config {
        check_config();
        return;
    }
    if options.eos_selftest {
        run_eos_selftest();
        return;
    }
    if let Some(path) = &options.init_config {
        match config::write_example(path) {
            Ok(()) => println!("已生成配置模板：{}", path.display()),
            Err(e) => {
                eprintln!("生成配置模板失败：{e}");
                process::exit(1);
            }
        }
        return;
    }

    // Windows 下 --hmcl 只作为引导：fork 出真正的工作进程，主进程等端口文件出现后退出。
    // 这与陶瓦的 --hmcl / --hmcl2 行为一致，HMCL 等启动器依赖这个约定。
    #[cfg(windows)]
    if !options.hmcl2 {
        if let Some(file) = &options.hmcl_file {
            spawn_windows_worker(file);
            return;
        }
    }

    logging::init(Some(logging::default_log_path()));

    let status = config::EosConfig::load();
    report_credentials(&status);

    let transport: Arc<dyn Transport> = match transport::select_transport(&status) {
        Ok(t) => Arc::from(t),
        Err(e) => {
            eprintln!("无法初始化传输后端：{e}");
            logging::error("Main", &e.to_string());
            process::exit(1);
        }
    };

    lock::clean_stale();

    // 已有实例在跑：作为「附属进程」复用端口，写回端口文件后退出。
    if let Some(port) = lock::existing_port() {
        if lock::is_alive(port) {
            logging::info("Main", &format!("复用已有实例，端口 {port}"));
            if let Some(file) = &options.hmcl_file {
                if let Err(e) = write_port_file(file, port) {
                    logging::error("Main", &format!("写入端口文件失败：{e}"));
                }
            }
            println!("已有 EnderLink Bridge 实例在 http://127.0.0.1:{port}/ 运行。");
            return;
        }
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let controller = Controller::new(
        Arc::clone(&transport),
        ControllerConfig {
            mc_port_override: options.mc_port,
            data_dir: lock::data_dir(),
            default_room_code: options.room_code,
        },
    );

    let server = match HttpServer::bind(Arc::clone(&controller), Arc::clone(&shutdown)) {
        Ok(server) => server,
        Err(e) => {
            eprintln!("无法启动本地 HTTP 服务：{e}");
            process::exit(1);
        }
    };
    let port = server.port;

    let _lock_guard = match lock::LockGuard::acquire(port) {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("无法创建锁文件：{e}");
            process::exit(1);
        }
    };

    if let Some(file) = &options.hmcl_file {
        if let Err(e) = write_port_file(file, port) {
            eprintln!("写入端口文件失败：{e}");
            process::exit(1);
        }
    }

    println!("EnderLink Bridge 已启动");
    println!("  传输后端：{}", controller.transport_name());
    println!("  本地接口：http://127.0.0.1:{port}/  （仅监听回环地址）");
    println!("  控制界面：http://127.0.0.1:{port}/state");
    if options.mc_port.is_some() {
        println!("  已手动指定 MC 端口：{}", options.mc_port.unwrap());
    }

    server.run();
    controller.reset();
    logging::info("Main", "进程退出");
}

/// `--check-config`：打印凭据 / SDK / 编译后端自检报告，并给出下一步操作。
fn check_config() {
    let report = config::inspect();
    println!("EOS 凭据自检");
    match &report.config_path {
        Some(path) => println!("  配置文件：{}", path.display()),
        None => println!("  配置文件：未找到（可用 --init-config 或 --import-credentials 生成）"),
    }
    for field in &report.fields {
        let mark = if field.present { "OK  " } else { "缺失" };
        let detail = field.preview.clone().unwrap_or_else(|| "—".to_string());
        println!("  [{mark}] {:<16} {:<20} {detail}", field.key, field.env_var);
    }
    match &report.sdk_header {
        Some(path) => println!("  EOS C SDK：{}", path.display()),
        None => println!("  EOS SDK：未找到（设置 EOS_SDK_DIR，或把动态库放到二进制旁）"),
    }
    println!(
        "  编译后端：{}",
        if cfg!(feature = "eos") {
            "eos（真实 EOS）"
        } else {
            "mock（未启用 eos feature）"
        }
    );

    let missing = report.missing();
    if missing.is_empty() {
        println!("  结论：五项凭据齐全 ✅");
        if report.sdk_header.is_none() {
            println!("  注意：未探测到 EOS SDK。编译时设置 EOS_SDK_DIR，");
            println!("        运行时把 EOSSDK-*-Shipping 动态库放到可执行文件旁。");
        }
        if cfg!(feature = "eos") {
            println!("  下一步：./enderlink-bridge --eos-selftest 验证真实匿名登录。");
        } else {
            println!("  下一步：cargo build --release --features eos（需 EOS_SDK_DIR）。");
        }
    } else {
        println!("  结论：还差 {} 项 —— {}", missing.len(), missing.join(", "));
        println!("  下一步：Epic 后台 → Product Settings → Clients");
        println!("    1) 新建 Client Policy，类型选 Peer2Peer（开放 Connect / Lobbies / P2P）");
        println!("    2) 新建 Client 并关联该策略");
        println!("    3) SDK Download & Credentials 取 Client ID / Client Secret");
        println!("    4) 填入 eos.properties 或设置 EOS_CLIENT_ID / EOS_CLIENT_SECRET，再跑一次 --check-config");
    }
}

/// `--eos-selftest`：用真实凭据跑 EOS_Initialize + 匿名设备登录，验证凭据与客户端策略。
fn run_eos_selftest() {
    #[cfg(feature = "eos")]
    {
        use enderlink_bridge::transport::eos;
        println!("EOS 自检：初始化 SDK 并尝试匿名设备登录…");
        match config::EosConfig::load() {
            LoadStatus::Ready(cfg) => match eos::selftest(&cfg) {
                Ok(puid) => {
                    let short = puid.chars().take(12).collect::<String>();
                    println!("  SDK 版本：{}", eos::sdk_version());
                    println!("  登录成功，ProductUserId：{short}…");
                    println!("  结论：凭据有效、Live 沙盒/部署可用、客户端策略允许匿名设备登录 ✅");
                    eos::shutdown_runtime(&cfg);
                }
                Err(e) => {
                    eprintln!("  EOS 自检失败：{e}");
                    eos::shutdown_runtime(&cfg);
                    process::exit(1);
                }
            },
            LoadStatus::Missing(fields) => {
                eprintln!("  凭据不齐，缺：{}", fields.join(", "));
                process::exit(1);
            }
        }
    }
    #[cfg(not(feature = "eos"))]
    {
        eprintln!("--eos-selftest 需要以 `cargo build --release --features eos` 编译后使用。");
        process::exit(1);
    }
}

/// `--import-credentials <file>`：从 Epic 后台复制的页面文本里提取凭据并落盘。
fn import_credentials(source: &Path) {
    let text = match fs::read_to_string(source) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("读取 {} 失败：{e}", source.display());
            process::exit(1);
        }
    };
    let target = env::var_os("BRIDGE_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("eos.properties"));

    match config::import_epic_export(&text, &target) {
        Ok(report) => {
            println!("已解析 {} → {}", source.display(), report.path.display());
            if let Some(name) = &report.product_name {
                println!("  产品：{name}");
            }
            if report.live_sandbox || report.live_deployment {
                println!(
                    "  页面标记：Live 沙盒={} / Live 部署={}",
                    if report.live_sandbox { "是" } else { "未标注" },
                    if report.live_deployment { "是" } else { "未标注" }
                );
            }
            if !report.written.is_empty() {
                println!("  写入：{}", report.written.join(", "));
            }
            if !report.kept.is_empty() {
                println!("  保留已有值：{}", report.kept.join(", "));
            }
            if report.client_missing {
                println!("  后台显示「尚无客户端」：Client ID / Client Secret 尚未生成");
            }
            if report.has_peer2peer_policy {
                println!("  已检测到 Peer2Peer 策略：请确认后台把客户端关联到它，");
                println!("  而不是仅含 Lobbies / Stats 等的自定义策略（缺 Connect 匿名登录会被拒）。");
            } else {
                println!("  未检测到 Peer2Peer 策略：客户端策略需开放 Connect 匿名登录 + Lobbies + P2P。");
            }
            if !report.missing.is_empty() {
                println!("  仍缺：{}", report.missing.join(", "));
            }
            println!();
            check_config();
        }
        Err(e) => {
            eprintln!("导入失败：{e}");
            process::exit(1);
        }
    }
}

fn report_credentials(status: &LoadStatus) {
    match status {
        LoadStatus::Missing(fields) => {
            logging::warn(
                "Config",
                &format!("EOS 凭据不齐（缺 {}），当前使用 Mock 传输后端", fields.join(", ")),
            );
            eprintln!("提示：运行 `enderlink-bridge --check-config` 查看还差什么；补齐后用 `cargo build --release --features eos` 重新编译即可切换到真实 EOS。");
        }
        LoadStatus::Ready(_) => {
            if cfg!(feature = "eos") {
                logging::info("Config", "EOS 凭据已就绪，使用真实 EOS 传输后端");
            } else {
                logging::warn(
                    "Config",
                    "检测到 EOS 凭据，但编译时未启用 eos feature，当前仍是 Mock 后端；请用 --features eos 重新编译",
                );
            }
        }
    }
}

/// `--hmcl <file>` 的端口回写：先写 `<file>.tmp` 再原子改名，保证读取方永远拿到完整内容。
fn write_port_file(path: &Path, port: u16) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    fs::write(&tmp, format!("{{\"port\": {port}}}"))?;
    fs::rename(&tmp, path)
}

#[cfg(windows)]
fn spawn_windows_worker(file: &Path) {
    use std::os::windows::process::CommandExt;

    let exe = env::current_exe().expect("无法定位自身可执行文件");
    process::Command::new(exe)
        .args(["--hmcl2", &file.to_string_lossy()])
        .creation_flags(0x0000_0008) // DETACHED_PROCESS
        .spawn()
        .expect("无法启动工作进程");

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if file.exists() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    eprintln!("工作进程未在 8 秒内写出端口文件");
    process::exit(1);
}

fn parse_args() -> Options {
    let args: Vec<String> = env::args().collect();
    let mut options = Options::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => options.help = true,
            "--hmcl" => {
                i += 1;
                options.hmcl_file = args.get(i).map(PathBuf::from);
            }
            "--hmcl2" => {
                i += 1;
                options.hmcl2 = true;
                options.hmcl_file = args.get(i).map(PathBuf::from);
            }
            "--mc-port" => {
                i += 1;
                options.mc_port = args.get(i).and_then(|s| s.parse().ok());
            }
            "--room-code" => {
                i += 1;
                options.room_code = args.get(i).cloned();
            }
            "--init-config" => {
                i += 1;
                options.init_config = Some(args.get(i).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("eos.properties")));
            }
            "--check-config" => options.check_config = true,
            "--eos-selftest" => options.eos_selftest = true,
            "--import-credentials" => {
                i += 1;
                match args.get(i) {
                    Some(path) => options.import_credentials = Some(PathBuf::from(path)),
                    None => {
                        eprintln!("--import-credentials 需要指定后台导出文本文件");
                        process::exit(2);
                    }
                }
            }
            other => eprintln!("忽略未知参数：{other}"),
        }
        i += 1;
    }
    options
}

fn print_help() {
    println!(
        r#"EnderLink Bridge —— 陶瓦联机形状的启动器接口 + EnderLink(EOS P2P) 连接内核

用法：enderlink-bridge [选项]

选项：
  --hmcl <file>       集成模式（对齐陶瓦）：HTTP 端口以 {{"port":N}} 写入 <file>
  --hmcl2 <file>      Windows 内部使用，等价于 --hmcl
  --mc-port <port>    手动指定本机 MC 局域网端口（跳过 UDP 组播扫描）
  --room-code <code>  固定房间号（8 位）
  --init-config [path] 生成 eos.properties 配置模板，默认写入当前目录
  --import-credentials <file>  从 Epic 后台导出的页面文本提取凭据并写入 eos.properties
  --check-config      自检：五项凭据 / EOS C SDK / 当前编译后端 / 下一步
  --eos-selftest      真实 EOS 自检：初始化 SDK + 匿名设备登录（需 --features eos 编译）
  --help              显示本帮助

环境变量：
  EOS_PRODUCT_ID / EOS_SANDBOX_ID / EOS_DEPLOYMENT_ID / EOS_CLIENT_ID / EOS_CLIENT_SECRET
  BRIDGE_CONFIG       指定 eos.properties 路径（也是 --import-credentials 的输出路径）

HTTP 接口（仅 127.0.0.1，全部 GET）：
  /meta  /state  /state/scanning  /state/guesting  /state/ide  /log  /panic
  /room/code  /room/password  /room/lock  /room/ban  /room/unban（扩展）
"#
    );
}
