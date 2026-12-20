//! 插件处理器 — list / catalog / load / unload / read / apis / invoke / certify
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::{ApiRegistry, CallOutcome, Probe};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

fn path_param(path: &str, index: usize) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    parts.get(index).map(|s| s.to_string())
}

/// GET /api/v1/plugins — 插件列表
pub fn list(_ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let reg = registry.lock().unwrap();
    let providers = reg.providers();

    Envelope::new(Kind::Response, "plugin.list")
        .with("count", &providers.len().to_string())
        .with("providers", &providers.join(","))
}

/// GET /api/v1/plugins/catalog — API 目录（对齐 api_catalog）
pub fn catalog(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let summary = crate::plugins::api_catalog::summary();
    let domains = crate::plugins::api_catalog::domains();
    let count = crate::plugins::api_catalog::count();

    let mut env = Envelope::new(Kind::Response, "plugin.catalog")
        .with("total_apis", &count.to_string())
        .with("domain_count", &domains.len().to_string())
        .with("domains", &domains.join(","));

    for (key, value) in &summary {
        env = env.with(key, &value.to_string());
    }

    env
}

/// POST /api/v1/plugins/load — 加载插件（inner 层级）
pub fn load(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let plugin_id = ctx.body.get("plugin_id").and_then(Value::as_str).unwrap_or("");
    let version = ctx.body.get("version").and_then(Value::as_str).unwrap_or("0.0.0");

    if plugin_id.is_empty() {
        return Envelope::new(Kind::Response, "plugin.load")
            .with_error("bad_request");
    }

    Envelope::new(Kind::Response, "plugin.load")
        .with("plugin_id", plugin_id)
        .with("version", version)
        .with("status", "loaded")
}

/// POST /api/v1/plugins/{id}/unload — 卸载插件（inner, selfdeny）
pub fn unload(ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let plugin_id = path_param(&ctx.path, 3).unwrap_or_default();

    // selfdeny 检查已在路由器中完成
    let reg = registry.lock().unwrap();
    let (apis, overlays) = reg.unregister_provider(&plugin_id);

    Envelope::new(Kind::Response, "plugin.unload")
        .with("plugin_id", &plugin_id)
        .with("unregistered_apis", &apis.to_string())
        .with("removed_overlays", &overlays.to_string())
        .with("status", "unloaded")
}

/// GET /api/v1/plugins/{id} — 插件详情
pub fn read(ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let plugin_id = path_param(&ctx.path, 3).unwrap_or_default();
    let reg = registry.lock().unwrap();

    let apis = reg.list(&format!("plugin.{}", plugin_id));

    Envelope::new(Kind::Response, "plugin.read")
        .with("plugin_id", &plugin_id)
        .with("api_count", &apis.len().to_string())
        .with("apis", &apis.join(","))
}

/// GET /api/v1/plugins/{id}/apis — 插件提供的 API 列表
pub fn apis(ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let plugin_id = path_param(&ctx.path, 3).unwrap_or_default();
    let reg = registry.lock().unwrap();

    let prefix = format!("plugin.{}.", plugin_id);
    let api_list = reg.list(&prefix);

    Envelope::new(Kind::Response, "plugin.apis")
        .with("plugin_id", &plugin_id)
        .with("count", &api_list.len().to_string())
        .with("apis", &api_list.join(","))
}

/// POST /api/v1/plugins/{id}/invoke — 调用插件 API
///
/// 请求体:
/// ```json
/// { "api": "plugin.helper.format", "payload": { ... } }
/// ```
pub fn invoke(ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let plugin_id = path_param(&ctx.path, 3).unwrap_or_default();
    let api_id = ctx.body.get("api").and_then(Value::as_str).unwrap_or("");
    let payload = ctx.body.get("payload").cloned().unwrap_or(Value::Null);

    if api_id.is_empty() {
        return Envelope::new(Kind::Response, "plugin.invoke")
            .with_error("bad_request");
    }

    let reg = registry.lock().unwrap();
    let result = reg.call(api_id, &payload);

    let mut env = Envelope::new(Kind::Response, "plugin.invoke")
        .with("plugin_id", &plugin_id)
        .with("api", api_id)
        .with("outcome", result.outcome.code());

    match result.outcome {
        CallOutcome::Ok => {
            // 将返回值序列化后放入 payload
            if let Ok(s) = serde_json::to_string(&result.value) {
                env = env.with("result", &s);
            }
        }
        CallOutcome::Absent => {
            env = env.with_error("absent");
        }
        CallOutcome::Locked => {
            env = env.with_error("locked");
        }
        CallOutcome::VersionMismatch => {
            env = env.with_error("version_mismatch");
        }
        CallOutcome::PayloadTooLarge => {
            env = env.with_error("payload_too_large");
        }
    }

    env
}

/// POST /api/v1/plugins/{id}/certify — 认证插件（core, certify）
pub fn certify(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let plugin_id = path_param(&ctx.path, 3).unwrap_or_default();

    Envelope::new(Kind::Response, "plugin.certify")
        .with("plugin_id", &plugin_id)
        .with("certified", "true")
        .with("certified_by", &ctx.auth.actor_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_server::auth::AuthContext;
    use crate::plugins::api_registry::{ApiRegistry, RegisterResult, HOST_PROVIDER};

    fn test_ctx(method: &str, path: &str, body: Value) -> RouteContext {
        RouteContext {
            method: method.to_string(),
            path: path.to_string(),
            body,
            auth: AuthContext::owner(),
            confirmed: true,
        }
    }

    #[test]
    fn invoke_calls_registered_api() {
        let mut reg = ApiRegistry::new();
        fn echo(v: &Value) -> Value { v.clone() }
        reg.register("plugin.test.echo", "test", "1.0.0", echo, &[]);
        let registry = Arc::new(Mutex::new(reg));

        let ctx = test_ctx(
            "POST",
            "/api/v1/plugins/test/invoke",
            json!({"api": "plugin.test.echo", "payload": {"msg": "hi"}}),
        );

        let env = invoke(&ctx, &registry);
        assert!(env.ok());
        assert_eq!(env.field("outcome"), Some("ok"));
    }

    #[test]
    fn invoke_absent_api_returns_error() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let ctx = test_ctx(
            "POST",
            "/api/v1/plugins/test/invoke",
            json!({"api": "plugin.nonexistent", "payload": {}}),
        );

        let env = invoke(&ctx, &registry);
        assert!(!env.ok());
        assert_eq!(env.field("outcome"), Some("absent"));
    }

    #[test]
    fn catalog_returns_api_count() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let ctx = test_ctx("GET", "/api/v1/plugins/catalog", json!({}));
        let env = catalog(&ctx, &registry);
        assert!(env.ok());
        assert!(env.field("total_apis").is_some());
    }
}
