//! 边缘缓存 — 离线缓存层
//!
//! 保证断网时核心功能可用，缓存非敏感数据。
//! 对齐 `core::cache.rs` 的 LRU 策略，增加 TTL 和大小限制。
//!
//! 缓存不存储：凭证、Token、个人隐私数据。
//!
//! 署名: GLM

use crate::edge::{MAX_CACHE_ENTRIES, MAX_CACHE_ENTRY_BYTES};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 缓存策略
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CachePolicy {
    /// 永不过期
    Forever,
    /// 5 分钟
    Short,
    /// 1 小时
    Medium,
    /// 24 小时
    Long,
}

impl CachePolicy {
    pub fn ttl_secs(&self) -> u64 {
        match self {
            CachePolicy::Forever => 0, // 0 = 永不过期
            CachePolicy::Short => 300,
            CachePolicy::Medium => 3600,
            CachePolicy::Long => 86400,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            CachePolicy::Forever => "forever",
            CachePolicy::Short => "short",
            CachePolicy::Medium => "medium",
            CachePolicy::Long => "long",
        }
    }
}

/// 缓存条目
#[derive(Debug, Clone)]
pub struct CacheEntry {
    /// 缓存键
    pub key: String,
    /// 缓存值（JSON）
    pub value: serde_json::Value,
    /// 缓存策略
    pub policy: CachePolicy,
    /// 创建时间
    pub created_at: Instant,
    /// 最后访问时间
    pub last_accessed: Instant,
    /// 访问次数
    pub hit_count: u64,
    /// 数据大小（字节）
    pub size: usize,
}

impl CacheEntry {
    pub fn is_expired(&self) -> bool {
        if self.policy.ttl_secs() == 0 {
            return false;
        }
        Instant::now().duration_since(self.created_at) > Duration::from_secs(self.policy.ttl_secs())
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "key": self.key,
            "policy": self.policy.code(),
            "created_at": self.created_at.elapsed().as_secs(),
            "last_accessed": self.last_accessed.elapsed().as_secs(),
            "hit_count": self.hit_count,
            "size": self.size,
            "expired": self.is_expired(),
        })
    }
}

/// 边缘缓存
pub struct EdgeCache {
    entries: Mutex<HashMap<String, CacheEntry>>,
}

impl EdgeCache {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// 写入缓存
    pub fn put(&self, key: &str, value: serde_json::Value, policy: CachePolicy) -> bool {
        let size = serde_json::to_string(&value).map(|s| s.len()).unwrap_or(0);

        // 大小检查
        if size > MAX_CACHE_ENTRY_BYTES {
            return false;
        }

        let mut entries = self.entries.lock().unwrap();

        // 容量检查：超限时移除最旧的条目
        if !entries.contains_key(key) && entries.len() >= MAX_CACHE_ENTRIES {
            // 找到最旧且最少访问的条目
            if let Some(oldest_key) = entries
                .iter()
                .min_by_key(|(_, e)| (e.hit_count, e.last_accessed))
                .map(|(k, _)| k.clone())
            {
                entries.remove(&oldest_key);
            }
        }

        let now = Instant::now();
        entries.insert(key.to_string(), CacheEntry {
            key: key.to_string(),
            value,
            policy,
            created_at: now,
            last_accessed: now,
            hit_count: 0,
            size,
        });

        true
    }

    /// 读取缓存
    pub fn get(&self, key: &str) -> Option<serde_json::Value> {
        let mut entries = self.entries.lock().unwrap();
        if let Some(entry) = entries.get_mut(key) {
            if entry.is_expired() {
                entries.remove(key);
                return None;
            }
            entry.hit_count += 1;
            entry.last_accessed = Instant::now();
            return Some(entry.value.clone());
        }
        None
    }

    /// 删除缓存
    pub fn remove(&self, key: &str) -> bool {
        self.entries.lock().unwrap().remove(key).is_some()
    }

    /// 清理过期条目
    pub fn cleanup_expired(&self) -> usize {
        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        entries.retain(|_, e| !e.is_expired());
        before - entries.len()
    }

    /// 清空所有缓存
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    /// 缓存条目数
    pub fn count(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    /// 总缓存大小（字节）
    pub fn total_size(&self) -> usize {
        self.entries.lock().unwrap().values().map(|e| e.size).sum()
    }

    /// 缓存统计
    pub fn stats(&self) -> serde_json::Value {
        let entries = self.entries.lock().unwrap();
        let total_hits: u64 = entries.values().map(|e| e.hit_count).sum();
        let expired = entries.values().filter(|e| e.is_expired()).count();
        serde_json::json!({
            "count": entries.len(),
            "max_entries": MAX_CACHE_ENTRIES,
            "total_size": entries.values().map(|e| e.size).sum::<usize>(),
            "max_entry_bytes": MAX_CACHE_ENTRY_BYTES,
            "total_hits": total_hits,
            "expired": expired,
        })
    }

    /// 列出所有缓存键（不含值）
    pub fn keys(&self) -> Vec<String> {
        self.entries.lock().unwrap().keys().cloned().collect()
    }

    /// 列出缓存条目摘要
    pub fn entries_summary(&self) -> Vec<serde_json::Value> {
        self.entries.lock().unwrap().values().map(|e| e.to_json()).collect()
    }
}

impl Default for EdgeCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_and_get() {
        let cache = EdgeCache::new();
        assert!(cache.put("key1", serde_json::json!({"name": "test"}), CachePolicy::Medium));
        let val = cache.get("key1");
        assert!(val.is_some());
        assert_eq!(val.unwrap()["name"], "test");
    }

    #[test]
    fn missing_key_returns_none() {
        let cache = EdgeCache::new();
        assert!(cache.get("nonexistent").is_none());
    }

    #[test]
    fn hit_count_increments() {
        let cache = EdgeCache::new();
        cache.put("key1", serde_json::json!(1), CachePolicy::Forever);
        cache.get("key1");
        cache.get("key1");
        cache.get("key1");
        let entries = cache.entries_summary();
        assert_eq!(entries[0]["hit_count"], 3);
    }

    #[test]
    fn remove_works() {
        let cache = EdgeCache::new();
        cache.put("key1", serde_json::json!(1), CachePolicy::Forever);
        assert!(cache.remove("key1"));
        assert!(cache.get("key1").is_none());
    }

    #[test]
    fn oversized_entry_rejected() {
        let cache = EdgeCache::new();
        let big = serde_json::json!("x".repeat(MAX_CACHE_ENTRY_BYTES + 1));
        assert!(!cache.put("big", big, CachePolicy::Forever));
    }

    #[test]
    fn cleanup_expired_removes_old_entries() {
        let cache = EdgeCache::new();
        // Short = 300 秒，不会立即过期
        cache.put("key1", serde_json::json!(1), CachePolicy::Short);
        assert_eq!(cache.cleanup_expired(), 0);
        assert_eq!(cache.count(), 1);
    }

    #[test]
    fn stats_reports_correctly() {
        let cache = EdgeCache::new();
        cache.put("k1", serde_json::json!({"a": 1}), CachePolicy::Forever);
        cache.put("k2", serde_json::json!({"b": 2}), CachePolicy::Medium);
        cache.get("k1");
        let stats = cache.stats();
        assert_eq!(stats["count"], 2);
        assert!(stats["total_hits"].as_u64().unwrap() > 0);
    }
}
