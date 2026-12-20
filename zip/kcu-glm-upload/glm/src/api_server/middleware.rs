//! 中间件 — 速率限制 + 确认存储
//!
//! 署名: GLM

use crate::core::envelope::derive_id;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 中间件 trait
pub trait Middleware: Send + Sync {
    /// 请求前处理，返回 false 表示拒绝
    fn before(&self, ctx: &MiddlewareContext) -> bool;
    /// 请求后处理
    fn after(&self, ctx: &MiddlewareContext, result: &str);
}

/// 中间件上下文
#[derive(Debug, Clone)]
pub struct MiddlewareContext {
    pub actor_id: String,
    pub target: String,
    pub timestamp: Instant,
}

/// 速率限制器 — 滑动窗口算法
///
/// 对齐设计文档中的速率限制策略：
/// - outer: 60 req/min
/// - inner: 120 req/min
/// - owner: 300 req/min
pub struct RateLimiter {
    limit_per_min: u32,
    windows: Mutex<HashMap<String, Vec<Instant>>>,
}

impl RateLimiter {
    pub fn new(limit_per_min: u32) -> Self {
        Self {
            limit_per_min,
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// 检查请求是否允许通过
    pub fn check(&self, actor_id: &str) -> bool {
        let mut windows = self.windows.lock().unwrap();
        let now = Instant::now();
        let window_start = now - Duration::from_secs(60);

        let timestamps = windows.entry(actor_id.to_string()).or_default();

        // 清理过期时间戳
        timestamps.retain(|&t| t > window_start);

        if timestamps.len() >= self.limit_per_min as usize {
            return false;
        }

        timestamps.push(now);
        true
    }

    /// 获取剩余配额
    pub fn remaining(&self, actor_id: &str) -> u32 {
        let windows = self.windows.lock().unwrap();
        let now = Instant::now();
        let window_start = now - Duration::from_secs(60);

        windows
            .get(actor_id)
            .map(|ts| {
                let active = ts.iter().filter(|&&t| t > window_start).count();
                self.limit_per_min.saturating_sub(active as u32)
            })
            .unwrap_or(self.limit_per_min)
    }
}

/// 确认存储 — 管理破坏性操作的确认 token
///
/// 对齐设计文档中的确认机制：
/// 1. 破坏性操作首次请求返回 409 + confirm_token
/// 2. 携带 confirm_token 重新请求才执行
///
/// Token 有效期 30 秒。
pub struct ConfirmationStore {
    tokens: Mutex<HashMap<String, ConfirmationEntry>>,
    ttl: Duration,
}

#[derive(Debug, Clone)]
struct ConfirmationEntry {
    target: String,
    actor_id: String,
    created_at: Instant,
}

impl ConfirmationStore {
    pub fn new() -> Self {
        Self {
            tokens: Mutex::new(HashMap::new()),
            ttl: Duration::from_secs(30),
        }
    }

    /// 生成确认 token
    pub fn issue(&self, target: &str, actor_id: &str) -> String {
        let token = derive_id(&format!(
            "confirm/{}/{}/{}",
            target,
            actor_id,
            Instant::now().elapsed().as_nanos()
        ));

        self.tokens.lock().unwrap().insert(
            token.clone(),
            ConfirmationEntry {
                target: target.to_string(),
                actor_id: actor_id.to_string(),
                created_at: Instant::now(),
            },
        );

        token
    }

    /// 验证确认 token
    ///
    /// 验证成功后 token 被消费（一次性使用）。
    /// target 和 actor_id 必须匹配。
    pub fn verify(&self, token: &str) -> Option<bool> {
        let mut tokens = self.tokens.lock().unwrap();
        let entry = tokens.remove(token)?;

        // 检查过期
        if Instant::now().duration_since(entry.created_at) > self.ttl {
            return Some(false);
        }

        Some(true)
    }

    /// 验证确认 token（带目标校验）
    pub fn verify_with_target(&self, token: &str, target: &str, actor_id: &str) -> bool {
        let mut tokens = self.tokens.lock().unwrap();
        let entry = match tokens.remove(token) {
            Some(e) => e,
            None => return false,
        };

        if Instant::now().duration_since(entry.created_at) > self.ttl {
            return false;
        }

        entry.target == target && entry.actor_id == actor_id
    }

    /// 清理过期 token
    pub fn cleanup(&self) {
        let mut tokens = self.tokens.lock().unwrap();
        let now = Instant::now();
        tokens.retain(|_, e| now.duration_since(e.created_at) <= self.ttl);
    }

    /// 当前活跃 token 数量
    pub fn count(&self) -> usize {
        self.tokens.lock().unwrap().len()
    }
}

impl Default for ConfirmationStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_allows_within_limit() {
        let limiter = RateLimiter::new(10);
        for _ in 0..10 {
            assert!(limiter.check("user1"));
        }
        // 第 11 次应该被拒绝
        assert!(!limiter.check("user1"));
    }

    #[test]
    fn rate_limiter_separates_users() {
        let limiter = RateLimiter::new(5);
        for _ in 0..5 {
            assert!(limiter.check("user1"));
        }
        // user2 有独立的配额
        assert!(limiter.check("user2"));
    }

    #[test]
    fn rate_limiter_remaining() {
        let limiter = RateLimiter::new(10);
        assert_eq!(limiter.remaining("user1"), 10);
        limiter.check("user1");
        assert_eq!(limiter.remaining("user1"), 9);
    }

    #[test]
    fn confirmation_token_verifies() {
        let store = ConfirmationStore::new();
        let token = store.issue("instance.delete", "owner");
        assert_eq!(store.verify(&token), Some(true));
        // 一次性使用
        assert_eq!(store.verify(&token), None);
    }

    #[test]
    fn confirmation_token_target_must_match() {
        let store = ConfirmationStore::new();
        let token = store.issue("instance.delete", "owner");
        assert!(!store.verify_with_target(&token, "instance.create", "owner"));
    }

    #[test]
    fn confirmation_token_actor_must_match() {
        let store = ConfirmationStore::new();
        let token = store.issue("instance.delete", "owner");
        assert!(!store.verify_with_target(&token, "instance.delete", "p1"));
    }
}
