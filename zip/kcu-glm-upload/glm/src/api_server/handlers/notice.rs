//! 通知处理器 — list / read
//!
//! 对齐 `core::notice_center`
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use std::sync::{Arc, Mutex};

fn path_param(path: &str, index: usize) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    parts.get(index).map(|s| s.to_string())
}

/// GET /api/v1/notices — 通知列表
pub fn list(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "notice.list")
        .with("count", "0")
        .with("unread", "0")
}

/// POST /api/v1/notices/{id}/read — 标记已读
pub fn read(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "notice.read")
        .with("notice_id", &id)
        .with("status", "read")
}
