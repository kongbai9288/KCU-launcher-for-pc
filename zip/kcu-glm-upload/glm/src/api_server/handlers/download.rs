//! 下载处理器 — history / create / read / cancel / sources / add_source
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use serde_json::Value;
use std::sync::{Arc, Mutex};

fn path_param(path: &str, index: usize) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    parts.get(index).map(|s| s.to_string())
}

/// GET /api/v1/downloads — 下载历史
pub fn history(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "download.history")
        .with("count", "0")
}

/// POST /api/v1/downloads — 创建下载任务
pub fn create(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let url = ctx.body.get("url").and_then(Value::as_str).unwrap_or("");
    let filename = ctx.body.get("filename").and_then(Value::as_str).unwrap_or("");

    if url.is_empty() {
        return Envelope::new(Kind::Response, "download.create")
            .with_error("bad_request");
    }

    let task_id = crate::core::envelope::derive_id(&format!("download/{}", url));

    Envelope::new(Kind::Response, "download.create")
        .with("id", &task_id)
        .with("url", url)
        .with("filename", filename)
        .with("status", "pending")
}

/// GET /api/v1/downloads/{id} — 下载详情
pub fn read(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "download.read")
        .with("id", &id)
        .with("status", "pending")
        .with("progress", "0")
}

/// DELETE /api/v1/downloads/{id} — 取消下载
pub fn cancel(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "download.cancel")
        .with("id", &id)
        .with("status", "cancelled")
}

/// GET /api/v1/downloads/sources — 下载源列表
pub fn sources(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "download.sources")
        .with("count", "0")
}

/// POST /api/v1/downloads/sources — 添加下载源（inner 层级）
pub fn add_source(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let url = ctx.body.get("url").and_then(Value::as_str).unwrap_or("");
    let name = ctx.body.get("name").and_then(Value::as_str).unwrap_or("");

    if url.is_empty() {
        return Envelope::new(Kind::Response, "download.sources.add")
            .with_error("bad_request");
    }

    Envelope::new(Kind::Response, "download.sources.add")
        .with("name", name)
        .with("url", url)
        .with("status", "added")
}
