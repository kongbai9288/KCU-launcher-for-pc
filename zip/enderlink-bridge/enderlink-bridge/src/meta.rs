//! `GET /meta` 响应：字段与陶瓦一致，便于启动器直接展示版本信息。

use serde_json::{json, Value};

/// 生成 `/meta` JSON。
pub fn meta_json(transport_name: &str) -> Value {
    let arch = std::env::consts::ARCH;
    let os = std::env::consts::OS;
    let family = std::env::consts::FAMILY;
    let env = if cfg!(target_env = "msvc") {
        "msvc"
    } else if cfg!(target_env = "gnu") {
        "gnu"
    } else {
        "unknown"
    };

    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "compile_timestamp": env!("BRIDGE_COMPILE_TIMESTAMP"),
        // 陶瓦这里写 EasyTier 版本；本程序用它标明实际传输后端。
        "easytier_version": format!("n/a ({transport_name} backend)"),
        // 陶瓦的脚手架服务端口；本实现不使用该 TCP 私有协议，置 0。
        "yggdrasil_port": 0,
        "target_tuple": format!("{arch}-{family}-{os}-{env}"),
        "target_arch": arch,
        "target_vendor": family,
        "target_os": os,
        "target_env": env,
        "backend": transport_name,
    })
}
