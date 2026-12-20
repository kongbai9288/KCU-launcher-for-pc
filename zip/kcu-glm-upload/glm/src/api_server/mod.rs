//! KCU Launcher REST API Server — HTTP API 层模块入口
//!
//! 在 kcu-core 内核之上提供 REST API，将启动器能力对外暴露。
//! 设计对齐 `core::envelope::Envelope` 信封系统和 `plugins::api_catalog` 三层安全模型。
//!
//! # 架构
//!
//! ```text
//! HTTP Request → Router → Auth Middleware → Route Decision → Handler → Envelope → HTTP Response
//! ```
//!
//! # 署名
//! GLM
//!
//! # 集成
//!
//! 在 `src/lib.rs` 中添加:
//! ```ignore
//! pub mod api;
//! pub mod core;
//! pub mod dispatcher;
//! pub mod lightweight;
//! pub mod updater;
//! pub mod plugins;
//! pub mod api_server;  // <-- 新增
//! ```
//!
//! 在 `src/api.rs` 的 `v1` 模块中添加:
//! ```ignore
//! pub mod v1 {
//!     pub use crate::core::asynk::CancelToken;
//!     pub use crate::core::envelope::{Envelope, Kind};
//!     pub use crate::core::popup::{CloseAction, PopupOpenError, PopupRegistry};
//!     pub use crate::core::client_ai::ClientAiGate;
//!     pub use crate::api_server::{ApiServer, ApiConfig, Router};  // <-- 新增
//! }
//! ```

pub mod router;
pub mod models;
pub mod auth;
pub mod middleware;
pub mod errors;
pub mod handlers;

pub use router::{Router, RouteContext, RouteResult};
pub use models::{ApiResponse, ApiRequest, PageQuery, PageResult};
pub use auth::{AuthContext, ActorTier, TokenStore};
pub use errors::{ApiError, ApiErrorCode};
pub use middleware::{Middleware, RateLimiter, ConfirmationStore};

use crate::core::envelope::{Envelope, Kind};
use crate::plugins::api_registry::ApiRegistry;
use std::sync::{Arc, Mutex};

/// API 服务器配置
#[derive(Debug, Clone)]
pub struct ApiConfig {
    /// 监听地址
    pub host: String,
    /// 监听端口
    pub port: u16,
    /// 认证 token（None 表示关闭认证，仅用于开发）
    pub auth_token: Option<String>,
    /// 速率限制（请求/分钟）
    pub rate_limit_per_min: u32,
    /// 最大请求体大小（字节）
    pub max_body_size: usize,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 9876,
            auth_token: None,
            rate_limit_per_min: 60,
            max_body_size: 64 * 1024, // 64KB, 对齐 MAX_PAYLOAD_BYTES
        }
    }
}

/// API 服务器主结构
///
/// 持有路由器、认证存储、确认存储和内核 ApiRegistry 的引用。
/// 所有共享状态使用 `Arc<Mutex<>>` 包装以支持多线程。
pub struct ApiServer {
    config: ApiConfig,
    router: Arc<Router>,
    auth_store: Arc<TokenStore>,
    confirmation_store: Arc<ConfirmationStore>,
    rate_limiter: Arc<RateLimiter>,
    registry: Arc<Mutex<ApiRegistry>>,
}

impl ApiServer {
    /// 创建新的 API 服务器实例
    pub fn new(config: ApiConfig, registry: ApiRegistry) -> Self {
        let auth_store = Arc::new(TokenStore::new(config.auth_token.clone()));
        let confirmation_store = Arc::new(ConfirmationStore::new());
        let rate_limiter = Arc::new(RateLimiter::new(config.rate_limit_per_min));
        let registry = Arc::new(Mutex::new(registry));
        let router = Arc::new(Router::new(registry.clone()));

        Self {
            config,
            router,
            auth_store,
            confirmation_store,
            rate_limiter,
            registry,
        }
    }

    /// 获取路由器引用
    pub fn router(&self) -> &Router {
        &self.router
    }

    /// 获取认证存储
    pub fn auth_store(&self) -> &TokenStore {
        &self.auth_store
    }

    /// 获取确认存储
    pub fn confirmation_store(&self) -> &ConfirmationStore {
        &self.confirmation_store
    }

    /// 获取速率限制器
    pub fn rate_limiter(&self) -> &RateLimiter {
        &self.rate_limiter
    }

    /// 获取配置
    pub fn config(&self) -> &ApiConfig {
        &self.config
    }

    /// 获取内核 API 注册表
    pub fn registry(&self) -> &Arc<Mutex<ApiRegistry>> {
        &self.registry
    }

    /// 处理一个 HTTP 请求，返回 Envelope 格式的响应
    ///
    /// 这是核心入口，内部执行完整的中间件链：
    /// 认证 → 速率限制 → 路由决策 → 处理器执行 → 响应封装
    pub fn handle_request(
        &self,
        method: &str,
        path: &str,
        body: &serde_json::Value,
        auth_header: Option<&str>,
    ) -> (u16, Envelope) {
        // 1. 解析认证
        let auth_ctx = match self.auth_store.authenticate(auth_header) {
            Ok(ctx) => ctx,
            Err(e) => {
                let env = Envelope::new(Kind::Response, "auth")
                    .with_error(&e.code().to_string());
                return (401, env);
            }
        };

        // 2. 速率限制
        if !self.rate_limiter.check(&auth_ctx.actor_id()) {
            let env = Envelope::new(Kind::Response, "rate_limit")
                .with_error("rate_limited");
            return (429, env);
        }

        // 3. 请求体大小检查
        let body_size = serde_json::to_string(body)
            .map(|s| s.len())
            .unwrap_or(0);
        if body_size > self.config.max_body_size {
            let env = Envelope::new(Kind::Response, "request")
                .with_error("payload_too_large");
            return (413, env);
        }

        // 4. 解析确认 token
        let confirm_token = body
            .get("confirm_token")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let confirmed = confirm_token
            .as_ref()
            .and_then(|t| self.confirmation_store.verify(t))
            .unwrap_or(false);

        // 5. 构建路由上下文
        let ctx = RouteContext {
            method: method.to_string(),
            path: path.to_string(),
            body: body.clone(),
            auth: auth_ctx,
            confirmed,
        };

        // 6. 路由分发
        match self.router.dispatch(&ctx) {
            RouteResult::Ok(envelope) => (200, envelope),
            RouteResult::Created(envelope) => (201, envelope),
            RouteResult::NeedsConfirmation(token, envelope) => {
                let mut env = envelope;
                env = env.with("confirm_token", &token);
                env = env.with("confirm_expires_in", "30");
                (409, env)
            }
            RouteResult::NotFound(target) => {
                let env = Envelope::new(Kind::Response, &target).with_error("not_found");
                (404, env)
            }
            RouteResult::Forbidden(target) => {
                let env = Envelope::new(Kind::Response, &target).with_error("forbidden");
                (403, env)
            }
            RouteResult::Denied(target, reason) => {
                let env = Envelope::new(Kind::Response, &target)
                    .with_error(&reason);
                (403, env)
            }
            RouteResult::Error(target, msg) => {
                let env = Envelope::new(Kind::Response, &target).with_error(&msg);
                (500, env)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_creates_with_default_config() {
        let registry = ApiRegistry::new();
        let server = ApiServer::new(ApiConfig::default(), registry);
        assert_eq!(server.config().port, 9876);
        assert_eq!(server.config().host, "127.0.0.1");
    }

    #[test]
    fn unauthenticated_request_returns_401() {
        let registry = ApiRegistry::new();
        let config = ApiConfig {
            auth_token: Some("secret".to_string()),
            ..Default::default()
        };
        let server = ApiServer::new(config, registry);
        let (status, env) = server.handle_request(
            "GET",
            "/api/v1/system/info",
            &serde_json::json!({}),
            None,
        );
        assert_eq!(status, 401);
        assert!(!env.ok());
    }

    #[test]
    fn authenticated_request_routes_to_handler() {
        let registry = ApiRegistry::new();
        let config = ApiConfig {
            auth_token: Some("secret".to_string()),
            ..Default::default()
        };
        let server = ApiServer::new(config, registry);
        let (status, env) = server.handle_request(
            "GET",
            "/api/v1/system/info",
            &serde_json::json!({}),
            Some("Bearer secret"),
        );
        assert_eq!(status, 200);
        assert!(env.ok());
    }

    #[test]
    fn unknown_route_returns_404() {
        let registry = ApiRegistry::new();
        let server = ApiServer::new(ApiConfig::default(), registry);
        let (status, env) = server.handle_request(
            "GET",
            "/api/v1/nonexistent",
            &serde_json::json!({}),
            None,
        );
        assert_eq!(status, 404);
        assert!(!env.ok());
    }
}
