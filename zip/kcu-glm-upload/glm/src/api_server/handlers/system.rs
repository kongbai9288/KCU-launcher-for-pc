//! 系统处理器 — info / health / stats / diagnostics / shutdown
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use serde_json::json;
use std::sync::{Arc, Mutex};

/// GET /api/v1/system/info — 启动器信息
pub fn info(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let data = json!({
        "name": "KCU Launcher",
        "version": "0.0.0",
        "edition": "2021",
        "api_version": "v1",
        "api_schema": crate::plugins::api_registry::API_SCHEMA,
        "license": "GPL-3.0",
        "author": "GLM",
    });

    Envelope::new(Kind::Response, "system.info")
        .with("name", "KCU Launcher")
        .with("version", "0.0.0")
        .with("api_version", "v1")
        .with("api_schema", &crate::plugins::api_registry::API_SCHEMA.to_string())
        .with("license", "GPL-3.0")
}

/// GET /api/v1/system/health — 健康检查
pub fn health(_ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let api_count = registry.lock().unwrap().len();

    Envelope::new(Kind::Response, "system.health")
        .with("status", "healthy")
        .with("api_count", &api_count.to_string())
        .with("uptime", &format!("{}", std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)))
}

/// GET /api/v1/system/stats — 运行统计
pub fn stats(_ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let reg = registry.lock().unwrap();
    let providers = reg.providers();
    let api_count = reg.len();

    Envelope::new(Kind::Response, "system.stats")
        .with("registered_apis", &api_count.to_string())
        .with("active_providers", &providers.len().to_string())
        .with("providers", &providers.join(","))
}

/// GET /api/v1/system/diagnostics — 诊断信息（inner 层级）
pub fn diagnostics(_ctx: &RouteContext, registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let reg = registry.lock().unwrap();
    let summary = crate::plugins::api_catalog::summary();

    let mut env = Envelope::new(Kind::Response, "system.diagnostics")
        .with("api_count", &reg.len().to_string())
        .with("provider_count", &reg.providers().len().to_string());

    for (key, value) in &summary {
        env = env.with(key, &value.to_string());
    }

    env
}

/// POST /api/v1/system/shutdown — 关闭启动器（core 层级，需确认）
pub fn shutdown(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "system.shutdown")
        .with("status", "shutting_down")
        .with("initiated_by", &ctx.auth.actor_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_server::auth::AuthContext;

    fn test_ctx() -> RouteContext {
        RouteContext {
            method: "GET".to_string(),
            path: "/api/v1/system/info".to_string(),
            body: json!({}),
            auth: AuthContext::owner(),
            confirmed: false,
        }
    }

    #[test]
    fn info_returns_launcher_name() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let env = info(&test_ctx(), &registry);
        assert!(env.ok());
        assert_eq!(env.field("name"), Some("KCU Launcher"));
    }

    #[test]
    fn health_returns_healthy() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let env = health(&test_ctx(), &registry);
        assert_eq!(env.field("status"), Some("healthy"));
    }
}
