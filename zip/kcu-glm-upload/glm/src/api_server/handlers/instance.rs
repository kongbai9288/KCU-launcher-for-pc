//! 实例处理器 — list / create / read / update / delete / launch / stop / progress / import / rollback
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// 从路径中提取参数
fn path_param(path: &str, index: usize) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    // 跳过 "api", "v1", 然后是域名和参数
    parts.get(index).map(|s| s.to_string())
}

/// GET /api/v1/instances — 列出所有实例
pub fn list(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    // 实际实现从 core::instance 读取
    Envelope::new(Kind::Response, "instance.list")
        .with("count", "0")
}

/// POST /api/v1/instances — 创建实例
pub fn create(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let name = ctx.body.get("name").and_then(Value::as_str).unwrap_or("unnamed");
    let version = ctx.body.get("version").and_then(Value::as_str).unwrap_or("latest");

    let instance_id = crate::core::envelope::derive_id(
        &format!("instance/{}", name)
    );

    Envelope::new(Kind::Response, "instance.create")
        .with("id", &instance_id)
        .with("name", name)
        .with("version", version)
        .with("status", "idle")
}

/// GET /api/v1/instances/{id} — 实例详情
pub fn read(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    if id.is_empty() {
        return Envelope::new(Kind::Response, "instance.read")
            .with_error("bad_request");
    }

    Envelope::new(Kind::Response, "instance.read")
        .with("id", &id)
        .with("status", "idle")
}

/// PUT /api/v1/instances/{id} — 更新实例
pub fn update(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "instance.update")
        .with("id", &id)
        .with("updated", "true")
}

/// DELETE /api/v1/instances/{id} — 删除实例（destructive, confirm）
pub fn delete(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "instance.delete")
        .with("id", &id)
        .with("deleted", "true")
}

/// POST /api/v1/instances/{id}/launch — 启动实例
pub fn launch(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "instance.launch")
        .with("id", &id)
        .with("status", "launching")
}

/// POST /api/v1/instances/{id}/stop — 停止实例
pub fn stop(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "instance.stop")
        .with("id", &id)
        .with("status", "stopped")
}

/// GET /api/v1/instances/{id}/progress — 启动进度
pub fn progress(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "instance.launch_progress")
        .with("id", &id)
        .with("percent", "0")
        .with("stage", "initializing")
}

/// POST /api/v1/instances/{id}/import — 导入实例（inner 层级）
pub fn import(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();
    let source = ctx.body.get("source").and_then(Value::as_str).unwrap_or("");

    Envelope::new(Kind::Response, "instance.import")
        .with("id", &id)
        .with("source", source)
        .with("status", "imported")
}

/// POST /api/v1/instances/{id}/rollback — 回滚实例（inner, confirm）
pub fn rollback(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 3).unwrap_or_default();
    let target_version = ctx.body.get("target_version").and_then(Value::as_str).unwrap_or("");

    Envelope::new(Kind::Response, "instance.rollback")
        .with("id", &id)
        .with("target_version", target_version)
        .with("status", "rolled_back")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_server::auth::AuthContext;

    fn ctx_with_path(method: &str, path: &str) -> RouteContext {
        RouteContext {
            method: method.to_string(),
            path: path.to_string(),
            body: json!({}),
            auth: AuthContext::owner(),
            confirmed: true,
        }
    }

    #[test]
    fn create_returns_instance_id() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let ctx = RouteContext {
            method: "POST".to_string(),
            path: "/api/v1/instances".to_string(),
            body: json!({"name": "test", "version": "1.0"}),
            auth: AuthContext::owner(),
            confirmed: false,
        };
        let env = create(&ctx, &registry);
        assert!(env.ok());
        assert_eq!(env.field("name"), Some("test"));
    }

    #[test]
    fn read_extracts_id_from_path() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let ctx = ctx_with_path("GET", "/api/v1/instances/abc123");
        let env = read(&ctx, &registry);
        assert_eq!(env.field("id"), Some("abc123"));
    }
}
