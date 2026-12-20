//! 极简日志：内存环形缓冲 + 可选文件，供 `GET /log?fetch=true` 读取。

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LINES: usize = 2000;

struct Logger {
    lines: Mutex<Vec<String>>,
    file: Mutex<Option<File>>,
}

fn logger() -> &'static Logger {
    static LOGGER: OnceLock<Logger> = OnceLock::new();
    LOGGER.get_or_init(|| Logger {
        lines: Mutex::new(Vec::new()),
        file: Mutex::new(None),
    })
}

/// 初始化日志文件（可为 `None`，只保留内存缓冲）。
pub fn init(log_file: Option<PathBuf>) {
    if let Some(path) = log_file {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(file) => *logger().file.lock().unwrap() = Some(file),
            Err(e) => eprintln!("[logging] 无法打开日志文件 {path:?}: {e}"),
        }
    }
}

fn write(level: &str, tag: &str, message: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let line = format!("[{secs}] [{level}] [{tag}] {message}");

    eprintln!("{line}");
    {
        let mut lines = logger().lines.lock().unwrap();
        lines.push(line.clone());
        if lines.len() > MAX_LINES {
            let overflow = lines.len() - MAX_LINES;
            lines.drain(0..overflow);
        }
    }
    if let Ok(mut guard) = logger().file.lock() {
        if let Some(file) = guard.as_mut() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }
}

pub fn info(tag: &str, message: &str) {
    write("INFO", tag, message);
}

pub fn warn(tag: &str, message: &str) {
    write("WARN", tag, message);
}

pub fn error(tag: &str, message: &str) {
    write("ERROR", tag, message);
}

/// 返回当前缓冲区里的全部日志（`/log` 用）。
pub fn snapshot() -> String {
    let lines = logger().lines.lock().unwrap();
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// 生成默认日志路径。
pub fn default_log_path() -> PathBuf {
    crate::lock::data_dir().join("application.log")
}

/// 供库使用者注入一条日志。
pub fn log(level: &str, tag: &str, message: &str) {
    write(level, tag, message);
}
