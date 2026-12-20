//! 配置处理器 — read / write / appearance / set_appearance / region
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use serde_json::Value;
use std::sync::{Arc, Mutex};

/// GET /api/v1/config — 读取配置
pub fn read(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "config.read")
        .with("language", "zh-CN")
        .with("theme", "auto")
        .with("max_concurrent_downloads", "3")
        .with("api_port", "9876")
}

/// PUT /api/v1/config — 写入配置（core 层级）
pub fn write(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let language = ctx.body.get("language").and_then(Value::as_str).unwrap_or("zh-CN");
    let theme = ctx.body.get("theme").and_then(Value::as_str).unwrap_or("auto");

    Envelope::new(Kind::Response, "config.write")
        .with("language", language)
        .with("theme", theme)
        .with("status", "saved")
}

/// GET /api/v1/config/appearance — 外观设置
pub fn appearance(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "config.appearance")
        .with("theme", "auto")
        .with("accent_color", "#0066CC")
        .with("font_size", "14")
        .with("banner_design", "default")
        .with("widget_layout", "standard")
}

/// PUT /api/v1/config/appearance — 更新外观（core 层级）
pub fn set_appearance(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let theme = ctx.body.get("theme").and_then(Value::as_str).unwrap_or("auto");
    let accent = ctx.body.get("accent_color").and_then(Value::as_str).unwrap_or("#0066CC");

    Envelope::new(Kind::Response, "config.appearance.set")
        .with("theme", theme)
        .with("accent_color", accent)
        .with("status", "saved")
}

/// GET /api/v1/config/region — 区域设置
pub fn region(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "config.region")
        .with("region", "cn")
        .with("download_mirror", "default")
        .with("timezone", "Asia/Shanghai")
}
