//! 认证模块 — Token 认证 + 权限校验
//!
//! 对齐 `core::consent` 授权机制和 `plugins::api_catalog::ActorTier`。
//!
//! 署名: GLM

use crate::core::envelope::derive_id;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 角色层级 — 对齐 `api_catalog::ActorTier`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorTier {
    /// 外部插件
    OuterPlugin,
    /// 认证内部插件
    CertifiedInner,
    /// 拥有者
    Owner,
}

impl ActorTier {
    pub fn code(&self) -> &'static str {
        match self {
            ActorTier::OuterPlugin => "outer_plugin",
            ActorTier::CertifiedInner => "certified_inner",
            ActorTier::Owner => "owner",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "outer_plugin" => Some(ActorTier::OuterPlugin),
            "certified_inner" => Some(ActorTier::CertifiedInner),
            "owner" => Some(ActorTier::Owner),
            _ => None,
        }
    }
}

/// 认证上下文 — 一次已认证请求的角色信息
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub actor_id: String,
    pub tier: ActorTier,
}

impl AuthContext {
    /// 创建 Owner 级别上下文（用于测试和内部调用）
    pub fn owner() -> Self {
        Self {
            actor_id: "owner".to_string(),
            tier: ActorTier::Owner,
        }
    }

    /// 创建外部插件上下文
    pub fn outer(plugin_id: &str) -> Self {
        Self {
            actor_id: plugin_id.to_string(),
            tier: ActorTier::OuterPlugin,
        }
    }

    /// 创建认证内部插件上下文
    pub fn inner(plugin_id: &str) -> Self {
        Self {
            actor_id: plugin_id.to_string(),
            tier: ActorTier::CertifiedInner,
        }
    }

    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub fn is_owner(&self) -> bool {
        self.tier == ActorTier::Owner
    }

    pub fn is_certified(&self) -> bool {
        self.tier == ActorTier::CertifiedInner || self.tier == ActorTier::Owner
    }
}

/// Token 存储管理
///
/// 管理认证 Token 的生成、验证和撤销。
/// Owner Token 在启动器首次运行时生成（对齐 `core::first_run`）。
/// 插件 Token 由 Owner 通过 `auth.consent` 授权生成。
pub struct TokenStore {
    /// Owner 级别的主 Token
    owner_token: Option<String>,
    /// 插件 Token → (actor_id, tier) 映射
    plugin_tokens: Mutex<HashMap<String, TokenEntry>>,
}

#[derive(Debug, Clone)]
struct TokenEntry {
    actor_id: String,
    tier: ActorTier,
    issued_at: Instant,
    expires_at: Option<Instant>,
}

impl TokenStore {
    /// 创建 Token 存储
    ///
    /// `owner_token` 为 None 时表示关闭认证（仅用于开发模式）。
    pub fn new(owner_token: Option<String>) -> Self {
        Self {
            owner_token,
            plugin_tokens: Mutex::new(HashMap::new()),
        }
    }

    /// 认证请求
    ///
    /// 解析 `Authorization: Bearer {token}` 头，
    /// 返回对应的 `AuthContext`。
    pub fn authenticate(&self, auth_header: Option<&str>) -> Result<AuthContext, AuthError> {
        // 如果未配置 owner_token，认证关闭，所有人视为 Owner
        if self.owner_token.is_none() {
            return Ok(AuthContext::owner());
        }

        let header = auth_header.ok_or(AuthError::MissingToken)?;
        let token = header
            .strip_prefix("Bearer ")
            .ok_or(AuthError::InvalidFormat)?;

        // 检查 Owner Token
        if let Some(owner) = &self.owner_token {
            if token == owner {
                return Ok(AuthContext::owner());
            }
        }

        // 检查插件 Token
        let tokens = self.plugin_tokens.lock().unwrap();
        if let Some(entry) = tokens.get(token) {
            // 检查过期
            if let Some(exp) = entry.expires_at {
                if Instant::now() > exp {
                    return Err(AuthError::TokenExpired);
                }
            }
            return Ok(AuthContext {
                actor_id: entry.actor_id.clone(),
                tier: entry.tier,
            });
        }

        Err(AuthError::InvalidToken)
    }

    /// 为插件签发 Token
    ///
    /// Owner 调用此方法为插件授权。
    /// 对齐 `auth.consent` API。
    pub fn issue_plugin_token(
        &self,
        actor_id: &str,
        tier: ActorTier,
        ttl_secs: Option<u64>,
    ) -> String {
        let token = derive_id(&format!(
            "token/{}/{}/{}",
            actor_id,
            tier.code(),
            Instant::now().elapsed().as_nanos()
        ));

        let entry = TokenEntry {
            actor_id: actor_id.to_string(),
            tier,
            issued_at: Instant::now(),
            expires_at: ttl_secs.map(|ttl| Instant::now() + Duration::from_secs(ttl)),
        };

        self.plugin_tokens
            .lock()
            .unwrap()
            .insert(token.clone(), entry);

        token
    }

    /// 撤销 Token
    pub fn revoke_token(&self, token: &str) -> bool {
        self.plugin_tokens
            .lock()
            .unwrap()
            .remove(token)
            .is_some()
    }

    /// 列出所有已签发的插件 Token（不含 token 值本身）
    pub fn list_tokens(&self) -> Vec<TokenInfo> {
        self.plugin_tokens
            .lock()
            .unwrap()
            .values()
            .map(|e| TokenInfo {
                actor_id: e.actor_id.clone(),
                tier: e.tier,
                expires_at: e.expires_at.map(|t| t.duration_since(Instant::now()).as_secs()),
            })
            .collect()
    }
}

/// Token 信息（不含敏感值）
#[derive(Debug, Clone)]
pub struct TokenInfo {
    pub actor_id: String,
    pub tier: ActorTier,
    pub expires_at: Option<u64>,
}

/// 认证错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    MissingToken,
    InvalidFormat,
    InvalidToken,
    TokenExpired,
}

impl AuthError {
    pub fn code(&self) -> &'static str {
        match self {
            AuthError::MissingToken => "missing_token",
            AuthError::InvalidFormat => "invalid_format",
            AuthError::InvalidToken => "invalid_token",
            AuthError::TokenExpired => "token_expired",
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            AuthError::MissingToken => "Authorization header is required",
            AuthError::InvalidFormat => "Expected 'Bearer {token}' format",
            AuthError::InvalidToken => "Invalid or unknown token",
            AuthError::TokenExpired => "Token has expired",
        }
    }
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_owner_token_means_auth_disabled() {
        let store = TokenStore::new(None);
        let ctx = store.authenticate(None).unwrap();
        assert!(ctx.is_owner());
    }

    #[test]
    fn missing_token_returns_error() {
        let store = TokenStore::new(Some("secret".to_string()));
        assert_eq!(store.authenticate(None).unwrap_err(), AuthError::MissingToken);
    }

    #[test]
    fn valid_owner_token_authenticates() {
        let store = TokenStore::new(Some("secret".to_string()));
        let ctx = store.authenticate(Some("Bearer secret")).unwrap();
        assert!(ctx.is_owner());
    }

    #[test]
    fn invalid_token_returns_error() {
        let store = TokenStore::new(Some("secret".to_string()));
        assert_eq!(
            store.authenticate(Some("Bearer wrong")).unwrap_err(),
            AuthError::InvalidToken
        );
    }

    #[test]
    fn plugin_token_works() {
        let store = TokenStore::new(Some("secret".to_string()));
        let token = store.issue_plugin_token("p1", ActorTier::OuterPlugin, None);
        let ctx = store.authenticate(Some(&format!("Bearer {}", token))).unwrap();
        assert_eq!(ctx.actor_id, "p1");
        assert_eq!(ctx.tier, ActorTier::OuterPlugin);
    }

    #[test]
    fn revoked_token_fails() {
        let store = TokenStore::new(Some("secret".to_string()));
        let token = store.issue_plugin_token("p1", ActorTier::OuterPlugin, None);
        assert!(store.revoke_token(&token));
        assert_eq!(
            store.authenticate(Some(&format!("Bearer {}", token))).unwrap_err(),
            AuthError::InvalidToken
        );
    }

    #[test]
    fn expired_token_fails() {
        let store = TokenStore::new(Some("secret".to_string()));
        let token = store.issue_plugin_token("p1", ActorTier::OuterPlugin, Some(0));
        // TTL=0 意味着立即过期
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert_eq!(
            store.authenticate(Some(&format!("Bearer {}", token))).unwrap_err(),
            AuthError::TokenExpired
        );
    }
}
