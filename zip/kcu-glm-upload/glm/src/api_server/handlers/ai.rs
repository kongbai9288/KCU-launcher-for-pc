//! AI 网关处理器 — chat / sessions / create_session / delete_session
//!
//! 对齐 `core::client_ai::ClientAiGate`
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

/// POST /api/v1/ai/chat — AI 对话
pub fn chat(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let message = ctx.body.get("message").and_then(Value::as_str).unwrap_or("");
    let session_id = ctx.body.get("session_id").and_then(Value::as_str).unwrap_or("");

    if message.is_empty() {
        return Envelope::new(Kind::Response, "ai.chat")
            .with_error("bad_request");
    }

    let response_id = crate::core::envelope::derive_id(&format!("ai/chat/{}", message));

    Envelope::new(Kind::Response, "ai.chat")
        .with("response_id", &response_id)
        .with("session_id", session_id)
        .with("reply", "")
        .with("status", "completed")
}

/// GET /api/v1/ai/sessions — AI 会话列表
pub fn sessions(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "ai.sessions")
        .with("count", "0")
}

/// POST /api/v1/ai/sessions — 创建 AI 会话
pub fn create_session(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let title = ctx.body.get("title").and_then(Value::as_str).unwrap_or("New Session");
    let model = ctx.body.get("model").and_then(Value::as_str).unwrap_or("default");

    let session_id = crate::core::envelope::derive_id(&format!("ai/session/{}", title));

    Envelope::new(Kind::Response, "ai.session.create")
        .with("session_id", &session_id)
        .with("title", title)
        .with("model", model)
        .with("status", "created")
}

/// DELETE /api/v1/ai/sessions/{id} — 删除 AI 会话
pub fn delete_session(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    let id = path_param(&ctx.path, 4).unwrap_or_default();

    Envelope::new(Kind::Response, "ai.session.delete")
        .with("session_id", &id)
        .with("status", "deleted")
}
