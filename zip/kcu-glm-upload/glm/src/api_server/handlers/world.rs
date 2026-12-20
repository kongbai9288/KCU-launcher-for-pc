//! 世界编辑器处理器 — list / create / read / update / delete
//!
//! 对齐 `core::world_editor`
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

/// GET /api/v1/world/projects — 项目列表
pub fn list(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "world.list")
        .with("count", "0")
}

/// POST /api/v1/world/projects — 创建项目
pub fn create(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let name = ctx.body.get("name").and_then(Value::as_str).unwrap_or("unnamed");

    let project_id = crate::core::envelope::derive_id(&format!("world/{}", name));

    Envelope::new(Kind::Response, "world.create")
        .with("id", &project_id)
        .with("name", name)
        .with("status", "created")
}

/// GET /api/v1/world/projects/{id} — 项目详情
pub fn read(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 4).unwrap_or_default();

    Envelope::new(Kind::Response, "world.read")
        .with("id", &id)
        .with("status", "idle")
}

/// PUT /api/v1/world/projects/{id} — 更新项目
pub fn update(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 4).unwrap_or_default();

    Envelope::new(Kind::Response, "world.update")
        .with("id", &id)
        .with("status", "updated")
}

/// DELETE /api/v1/world/projects/{id} — 删除项目（confirm）
pub fn delete(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 4).unwrap_or_default();

    Envelope::new(Kind::Response, "world.delete")
        .with("id", &id)
        .with("status", "deleted")
}
