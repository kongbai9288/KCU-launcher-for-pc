//! 更新处理器 — check / apply / policy / set_policy
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use serde_json::Value;
use std::sync::{Arc, Mutex};

/// GET /api/v1/updates/check — 检查更新
pub fn check(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "update.check")
        .with("current_version", "0.0.0")
        .with("latest_version", "0.0.0")
        .with("has_update", "false")
        .with("verified", "true")
}

/// POST /api/v1/updates/apply — 应用更新（core, confirm）
pub fn apply(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let version = ctx.body.get("version").and_then(Value::as_str).unwrap_or("latest");

    Envelope::new(Kind::Response, "update.apply")
        .with("target_version", version)
        .with("status", "applying")
        .with("initiated_by", &ctx.auth.actor_id)
}

/// GET /api/v1/updates/policy — 更新策略（inner 层级）
pub fn policy(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "update.policy")
        .with("auto_check", "true")
        .with("auto_download", "false")
        .with("auto_install", "false")
        .with("channel", "stable")
        .with("require_signature", "true")
}

/// PUT /api/v1/updates/policy — 修改更新策略（core 层级）
pub fn set_policy(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let auto_check = ctx.body.get("auto_check").and_then(Value::as_bool).unwrap_or(true);
    let channel = ctx.body.get("channel").and_then(Value::as_str).unwrap_or("stable");

    Envelope::new(Kind::Response, "update.policy.set")
        .with("auto_check", &auto_check.to_string())
        .with("channel", channel)
        .with("status", "updated")
}
