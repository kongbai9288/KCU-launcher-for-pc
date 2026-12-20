//! API 路由器 — 路由匹配 + 分发
//!
//! 基于 `plugins::api_catalog` 的三层安全模型进行路由决策。
//! 每个路由条目携带目标标识、层级、flags，对齐内核 `ApiSpec`。
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::plugins::api_registry::ApiRegistry;
use crate::api_server::{
    auth::{AuthContext, ActorTier},
    errors::ApiError,
    models::ApiResponse,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// 路由上下文 — 一次 HTTP 请求的完整信息
#[derive(Debug, Clone)]
pub struct RouteContext {
    pub method: String,
    pub path: String,
    pub body: Value,
    pub auth: AuthContext,
    pub confirmed: bool,
}

/// 路由结果
#[derive(Debug)]
pub enum RouteResult {
    /// 200 OK
    Ok(Envelope),
    /// 201 Created
    Created(Envelope),
    /// 409 Needs Confirmation — 携带 confirm_token
    NeedsConfirmation(String, Envelope),
    /// 404 Not Found
    NotFound(String),
    /// 403 Forbidden — 权限不足
    Forbidden(String),
    /// 403 Denied — 路由决策拒绝（如 self-deny, remote transport）
    Denied(String, String),
    /// 500 Internal Error
    Error(String, String),
}

/// API 层级 — 对齐 `api_catalog::ApiTier`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiTier {
    Outer,
    Inner,
    Core,
}

impl ApiTier {
    pub fn code(&self) -> &'static str {
        match self {
            ApiTier::Outer => "outer",
            ApiTier::Inner => "inner",
            ApiTier::Core => "core",
        }
    }
}

/// 路由条目
#[derive(Debug, Clone)]
struct RouteEntry {
    method: &'static str,
    pattern: &'static str,
    target: &'static str,
    tier: ApiTier,
    flags: &'static [&'static str],
    handler: fn(&RouteContext, &Arc<Mutex<ApiRegistry>>) -> Envelope,
}

impl RouteEntry {
    fn has(&self, flag: &str) -> bool {
        self.flags.contains(&flag)
    }

    fn needs_confirmation(&self) -> bool {
        self.has("confirm")
    }

    fn is_destructive(&self) -> bool {
        self.has("destructive")
    }
}

/// 路由器
pub struct Router {
    routes: Vec<RouteEntry>,
    registry: Arc<Mutex<ApiRegistry>>,
}

impl Router {
    /// 创建路由器并注册所有 API 路由
    pub fn new(registry: Arc<Mutex<ApiRegistry>>) -> Self {
        let routes = build_routes();
        Self { routes, registry }
    }

    /// 分发请求
    pub fn dispatch(&self, ctx: &RouteContext) -> RouteResult {
        // 去掉 /api/v1 前缀
        let prefix = "/api/v1";
        let path = if ctx.path.starts_with(prefix) {
            &ctx.path[prefix.len()..]
        } else {
            &ctx.path
        };

        // 匹配路由
        let entry = match self.match_route(&ctx.method, path) {
            Some(e) => e,
            None => return RouteResult::NotFound(path.to_string()),
        };

        // 权限检查：ActorTier 必须满足 API 层级要求
        if !self.check_tier(&entry, &ctx.auth) {
            return RouteResult::Forbidden(entry.target.to_string());
        }

        // selfdeny 检查：插件不能操作自身
        if entry.has("selfdeny") {
            if let Some(target_id) = extract_path_param(path, 2) {
                if target_id == ctx.auth.actor_id() && ctx.auth.tier != ActorTier::Owner {
                    return RouteResult::Denied(
                        entry.target.to_string(),
                        "self_management_denied".to_string(),
                    );
                }
            }
        }

        // 破坏性操作需要确认
        if entry.needs_confirmation() && !ctx.confirmed {
            let confirm_token = crate::core::envelope::derive_id(
                &format!("{}{}{}", entry.target, ctx.auth.actor_id(), std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0))
            );
            let env = Envelope::new(Kind::Response, entry.target)
                .with_error("needs_confirmation");
            return RouteResult::NeedsConfirmation(confirm_token, env);
        }

        // 执行处理器
        let envelope = (entry.handler)(ctx, &self.registry);

        // 根据方法判断状态码
        if ctx.method == "POST" {
            RouteResult::Created(envelope)
        } else {
            RouteResult::Ok(envelope)
        }
    }

    /// 路由匹配
    fn match_route(&self, method: &str, path: &str) -> Option<&RouteEntry> {
        self.routes.iter().find(|r| {
            r.method == method && match_pattern(r.pattern, path)
        })
    }

    /// 权限检查
    fn check_tier(&self, entry: &RouteEntry, auth: &AuthContext) -> bool {
        match entry.tier {
            ApiTier::Outer => true,
            ApiTier::Inner => {
                auth.tier == ActorTier::CertifiedInner || auth.tier == ActorTier::Owner
            }
            ApiTier::Core => auth.tier == ActorTier::Owner,
        }
    }
}

/// 匹配路由模式（支持 `{param}` 占位符）
fn match_pattern(pattern: &str, path: &str) -> bool {
    let pat_parts: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let path_parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    if pat_parts.len() != path_parts.len() {
        return false;
    }

    pat_parts.iter().zip(path_parts.iter()).all(|(p, v)| {
        p.starts_with('{') && p.ends_with('}') || p == v
    })
}

/// 提取路径参数
fn extract_path_param(path: &str, index: usize) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    parts.get(index).map(|s| s.to_string())
}

/// 构建所有路由
fn build_routes() -> Vec<RouteEntry> {
    use crate::api_server::handlers;

    vec![
        // === 系统 ===
        RouteEntry {
            method: "GET", pattern: "/system/info", target: "system.info",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::system::info,
        },
        RouteEntry {
            method: "GET", pattern: "/system/health", target: "system.health",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::system::health,
        },
        RouteEntry {
            method: "GET", pattern: "/system/stats", target: "system.stats",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::system::stats,
        },
        RouteEntry {
            method: "GET", pattern: "/system/diagnostics", target: "system.diagnostics",
            tier: ApiTier::Inner, flags: &[],
            handler: handlers::system::diagnostics,
        },
        RouteEntry {
            method: "POST", pattern: "/system/shutdown", target: "system.shutdown",
            tier: ApiTier::Core, flags: &["confirm"],
            handler: handlers::system::shutdown,
        },

        // === 实例 ===
        RouteEntry {
            method: "GET", pattern: "/instances", target: "instance.list",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::list,
        },
        RouteEntry {
            method: "POST", pattern: "/instances", target: "instance.create",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::create,
        },
        RouteEntry {
            method: "GET", pattern: "/instances/{id}", target: "instance.read",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::read,
        },
        RouteEntry {
            method: "PUT", pattern: "/instances/{id}", target: "instance.update",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::update,
        },
        RouteEntry {
            method: "DELETE", pattern: "/instances/{id}", target: "instance.delete",
            tier: ApiTier::Outer, flags: &["destructive", "confirm"],
            handler: handlers::instance::delete,
        },
        RouteEntry {
            method: "POST", pattern: "/instances/{id}/launch", target: "instance.launch",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::launch,
        },
        RouteEntry {
            method: "POST", pattern: "/instances/{id}/stop", target: "instance.stop",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::stop,
        },
        RouteEntry {
            method: "GET", pattern: "/instances/{id}/progress", target: "instance.launch_progress",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::instance::progress,
        },
        RouteEntry {
            method: "POST", pattern: "/instances/{id}/import", target: "instance.import",
            tier: ApiTier::Inner, flags: &[],
            handler: handlers::instance::import,
        },
        RouteEntry {
            method: "POST", pattern: "/instances/{id}/rollback", target: "instance.rollback",
            tier: ApiTier::Inner, flags: &["confirm"],
            handler: handlers::instance::rollback,
        },

        // === 插件 ===
        RouteEntry {
            method: "GET", pattern: "/plugins", target: "plugin.list",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::plugin::list,
        },
        RouteEntry {
            method: "GET", pattern: "/plugins/catalog", target: "plugin.catalog",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::plugin::catalog,
        },
        RouteEntry {
            method: "POST", pattern: "/plugins/load", target: "plugin.load",
            tier: ApiTier::Inner, flags: &[],
            handler: handlers::plugin::load,
        },
        RouteEntry {
            method: "POST", pattern: "/plugins/{id}/unload", target: "plugin.unload",
            tier: ApiTier::Inner, flags: &["selfdeny"],
            handler: handlers::plugin::unload,
        },
        RouteEntry {
            method: "GET", pattern: "/plugins/{id}", target: "plugin.read",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::plugin::read,
        },
        RouteEntry {
            method: "GET", pattern: "/plugins/{id}/apis", target: "plugin.apis",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::plugin::apis,
        },
        RouteEntry {
            method: "POST", pattern: "/plugins/{id}/invoke", target: "plugin.invoke",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::plugin::invoke,
        },
        RouteEntry {
            method: "POST", pattern: "/plugins/{id}/certify", target: "plugin.certify",
            tier: ApiTier::Core, flags: &["certify"],
            handler: handlers::plugin::certify,
        },

        // === 下载 ===
        RouteEntry {
            method: "GET", pattern: "/downloads", target: "download.history",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::download::history,
        },
        RouteEntry {
            method: "POST", pattern: "/downloads", target: "download.create",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::download::create,
        },
        RouteEntry {
            method: "GET", pattern: "/downloads/{id}", target: "download.read",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::download::read,
        },
        RouteEntry {
            method: "DELETE", pattern: "/downloads/{id}", target: "download.cancel",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::download::cancel,
        },
        RouteEntry {
            method: "GET", pattern: "/downloads/sources", target: "download.sources",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::download::sources,
        },
        RouteEntry {
            method: "POST", pattern: "/downloads/sources", target: "download.sources.add",
            tier: ApiTier::Inner, flags: &[],
            handler: handlers::download::add_source,
        },

        // === 更新 ===
        RouteEntry {
            method: "GET", pattern: "/updates/check", target: "update.check",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::update::check,
        },
        RouteEntry {
            method: "POST", pattern: "/updates/apply", target: "update.apply",
            tier: ApiTier::Core, flags: &["confirm"],
            handler: handlers::update::apply,
        },
        RouteEntry {
            method: "GET", pattern: "/updates/policy", target: "update.policy",
            tier: ApiTier::Inner, flags: &[],
            handler: handlers::update::policy,
        },
        RouteEntry {
            method: "PUT", pattern: "/updates/policy", target: "update.policy.set",
            tier: ApiTier::Core, flags: &[],
            handler: handlers::update::set_policy,
        },

        // === 配置 ===
        RouteEntry {
            method: "GET", pattern: "/config", target: "config.read",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::config::read,
        },
        RouteEntry {
            method: "PUT", pattern: "/config", target: "config.write",
            tier: ApiTier::Core, flags: &[],
            handler: handlers::config::write,
        },
        RouteEntry {
            method: "GET", pattern: "/config/appearance", target: "config.appearance",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::config::appearance,
        },
        RouteEntry {
            method: "PUT", pattern: "/config/appearance", target: "config.appearance.set",
            tier: ApiTier::Core, flags: &[],
            handler: handlers::config::set_appearance,
        },
        RouteEntry {
            method: "GET", pattern: "/config/region", target: "config.region",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::config::region,
        },

        // === AI ===
        RouteEntry {
            method: "POST", pattern: "/ai/chat", target: "ai.chat",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::ai::chat,
        },
        RouteEntry {
            method: "GET", pattern: "/ai/sessions", target: "ai.sessions",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::ai::sessions,
        },
        RouteEntry {
            method: "POST", pattern: "/ai/sessions", target: "ai.session.create",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::ai::create_session,
        },
        RouteEntry {
            method: "DELETE", pattern: "/ai/sessions/{id}", target: "ai.session.delete",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::ai::delete_session,
        },

        // === 搜索 ===
        RouteEntry {
            method: "GET", pattern: "/search", target: "search.query",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::search::query,
        },
        RouteEntry {
            method: "GET", pattern: "/search/filters", target: "search.filters",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::search::filters,
        },

        // === 通知 ===
        RouteEntry {
            method: "GET", pattern: "/notices", target: "notice.list",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::notice::list,
        },
        RouteEntry {
            method: "POST", pattern: "/notices/{id}/read", target: "notice.read",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::notice::read,
        },

        // === 世界编辑器 ===
        RouteEntry {
            method: "GET", pattern: "/world/projects", target: "world.list",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::world::list,
        },
        RouteEntry {
            method: "POST", pattern: "/world/projects", target: "world.create",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::world::create,
        },
        RouteEntry {
            method: "GET", pattern: "/world/projects/{id}", target: "world.read",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::world::read,
        },
        RouteEntry {
            method: "PUT", pattern: "/world/projects/{id}", target: "world.update",
            tier: ApiTier::Outer, flags: &[],
            handler: handlers::world::update,
        },
        RouteEntry {
            method: "DELETE", pattern: "/world/projects/{id}", target: "world.delete",
            tier: ApiTier::Outer, flags: &["confirm"],
            handler: handlers::world::delete,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_matches_exact() {
        assert!(match_pattern("/system/info", "/system/info"));
        assert!(!match_pattern("/system/info", "/system/health"));
    }

    #[test]
    fn pattern_matches_with_param() {
        assert!(match_pattern("/instances/{id}", "/instances/abc123"));
        assert!(match_pattern("/instances/{id}/launch", "/instances/abc123/launch"));
        assert!(!match_pattern("/instances/{id}", "/instances"));
    }

    #[test]
    fn router_dispatches_known_route() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let router = Router::new(registry);
        let ctx = RouteContext {
            method: "GET".to_string(),
            path: "/api/v1/system/info".to_string(),
            body: json!({}),
            auth: AuthContext::owner(),
            confirmed: false,
        };
        match router.dispatch(&ctx) {
            RouteResult::Ok(env) => assert!(env.ok()),
            other => panic!("expected Ok, got {:?}", other),
        }
    }

    #[test]
    fn router_returns_404_for_unknown() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let router = Router::new(registry);
        let ctx = RouteContext {
            method: "GET".to_string(),
            path: "/api/v1/nonexistent".to_string(),
            body: json!({}),
            auth: AuthContext::owner(),
            confirmed: false,
        };
        match router.dispatch(&ctx) {
            RouteResult::NotFound(_) => {}
            other => panic!("expected NotFound, got {:?}", other),
        }
    }

    #[test]
    fn destructive_route_needs_confirmation() {
        let registry = Arc::new(Mutex::new(ApiRegistry::new()));
        let router = Router::new(registry);
        let ctx = RouteContext {
            method: "DELETE".to_string(),
            path: "/api/v1/instances/abc".to_string(),
            body: json!({}),
            auth: AuthContext::owner(),
            confirmed: false,
        };
        match router.dispatch(&ctx) {
            RouteResult::NeedsConfirmation(token, env) => {
                assert!(!token.is_empty());
                assert!(!env.ok());
            }
            other => panic!("expected NeedsConfirmation, got {:?}", other),
        }
    }
}
