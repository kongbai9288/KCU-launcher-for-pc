//! 内核缓存层 — 防过长 + TTL 淘汰 + LRU + 零化
//!
//! 位于内核守卫之下、Vault 之上的轻量级缓存层。
//! 核心安全约束：
//! 1. **防过长** — 单条目值超过 `MAX_ENTRY_BYTES` 直接拒绝，防止内存膨胀
//! 2. **TTL 过期** — 每条目带 TTL，到期后自动零化并移除
//! 3. **LRU 淘汰** — 容量满时淘汰最久未使用的条目（零化后移除）
//! 4. **不缓存凭证** — 标记为 credential 类的条目被拒绝（凭证只入 Vault）
//! 5. **零化内存** — 淘汰/过期/删除时覆写内存（对齐 Vault 的 Drop 零化）
//!
//! 署名: GLM

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// 单条目最大字节数（防过长）— 256KB
pub const MAX_ENTRY_BYTES: usize = 256 * 1024;

/// 单条目 Key 最大长度
pub const MAX_KEY_LEN: usize = 128;

/// 默认缓存容量（条目数）
pub const DEFAULT_CAPACITY: usize = 512;

/// 默认 TTL（秒）— 5 分钟
pub const DEFAULT_TTL_SECS: u64 = 300;

/// 零化填充值（对齐 kernel::ZEROIZE_FILL）
const ZEROIZE: u8 = 0;

/// 缓存条目分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CacheTier {
    /// 系统级缓存（高优先级，淘汰最后）
    System,
    /// API 响应缓存
    ApiResponse,
    /// 插件数据缓存
    PluginData,
    /// MCP 调用缓存（最低优先级，淘汰最先）
    McpCall,
    /// 边缘代理缓存
    EdgeProxy,
}

impl CacheTier {
    pub fn code(&self) -> &'static str {
        match self {
            CacheTier::System => "system",
            CacheTier::ApiResponse => "api_response",
            CacheTier::PluginData => "plugin_data",
            CacheTier::McpCall => "mcp_call",
            CacheTier::EdgeProxy => "edge_proxy",
        }
    }

    /// 淘汰优先级（数值越大越先淘汰）
    pub fn eviction_priority(&self) -> u8 {
        match self {
            CacheTier::System => 0,
            CacheTier::ApiResponse => 1,
            CacheTier::PluginData => 2,
            CacheTier::EdgeProxy => 3,
            CacheTier::McpCall => 4,
        }
    }
}

/// 缓存条目（内部，含值字节）
struct CacheEntry {
    /// 条目值（字节形式，便于零化）
    value: Vec<u8>,
    /// 分类
    tier: CacheTier,
    /// 创建时间戳
    created_at: u64,
    /// 过期时间戳
    expires_at: u64,
    /// 最后访问时间戳
    last_accessed: u64,
    /// 访问次数
    access_count: u64,
    /// 条目大小（字节）
    size_bytes: usize,
    /// 是否已被零化
    zeroized: bool,
}

impl Drop for CacheEntry {
    fn drop(&mut self) {
        if !self.zeroized {
            for byte in self.value.iter_mut() {
                *byte = ZEROIZE;
            }
            self.zeroized = true;
        }
    }
}

/// 缓存配置
#[derive(Debug, Clone)]
pub struct CacheConfig {
    /// 最大容量（条目数）
    pub capacity: usize,
    /// 默认 TTL（秒）
    pub default_ttl_secs: u64,
    /// 单条目最大字节数
    pub max_entry_bytes: usize,
    /// 单条目 Key 最大长度
    pub max_key_len: usize,
    /// 是否拒绝凭证类条目
    pub reject_credentials: bool,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            capacity: DEFAULT_CAPACITY,
            default_ttl_secs: DEFAULT_TTL_SECS,
            max_entry_bytes: MAX_ENTRY_BYTES,
            max_key_len: MAX_KEY_LEN,
            reject_credentials: true,
        }
    }
}

impl CacheConfig {
    pub fn production() -> Self {
        Self::default()
    }

    /// 紧凑模式 — 降低容量和 TTL
    pub fn compact() -> Self {
        Self {
            capacity: 128,
            default_ttl_secs: 60,
            max_entry_bytes: 64 * 1024,
            max_key_len: 64,
            reject_credentials: true,
        }
    }

    /// 锁定模式 — 极低容量，极短 TTL
    pub fn lockdown() -> Self {
        Self {
            capacity: 32,
            default_ttl_secs: 15,
            max_entry_bytes: 16 * 1024,
            max_key_len: 32,
            reject_credentials: true,
        }
    }
}

/// 缓存错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheError {
    /// 条目值过长（防过长保护）
    EntryTooLarge { actual: usize, max: usize },
    /// Key 过长
    KeyTooLong { actual: usize, max: usize },
    /// 条目不存在
    NotFound,
    /// 条目已过期
    Expired,
    /// 拒绝缓存凭证（安全策略）
    CredentialRejected,
    /// 缓存已满
    CacheFull,
    /// 缓存被锁定
    Locked,
}

impl CacheError {
    pub fn code(&self) -> &'static str {
        match self {
            CacheError::EntryTooLarge { .. } => "entry_too_large",
            CacheError::KeyTooLong { .. } => "key_too_long",
            CacheError::NotFound => "not_found",
            CacheError::Expired => "expired",
            CacheError::CredentialRejected => "credential_rejected",
            CacheError::CacheFull => "cache_full",
            CacheError::Locked => "locked",
        }
    }
}

/// 缓存统计
#[derive(Debug, Clone)]
pub struct CacheStats {
    pub total_entries: usize,
    pub total_bytes: usize,
    pub capacity: usize,
    pub hit_count: u64,
    pub miss_count: u64,
    pub eviction_count: u64,
    pub expired_count: u64,
    pub rejected_too_large: u64,
    pub rejected_credential: u64,
}

impl CacheStats {
    pub fn hit_rate(&self) -> f64 {
        let total = self.hit_count + self.miss_count;
        if total == 0 { 0.0 } else { self.hit_count as f64 / total as f64 }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "total_entries": self.total_entries,
            "total_bytes": self.total_bytes,
            "capacity": self.capacity,
            "utilization": if self.capacity > 0 { self.total_entries as f64 / self.capacity as f64 } else { 0.0 },
            "hit_count": self.hit_count,
            "miss_count": self.miss_count,
            "hit_rate": format!("{:.2}%", self.hit_rate() * 100.0),
            "eviction_count": self.eviction_count,
            "expired_count": self.expired_count,
            "rejected_too_large": self.rejected_too_large,
            "rejected_credential": self.rejected_credential,
        })
    }
}

/// 凭证关键词（用于检测并拒绝凭证类条目）
const CREDENTIAL_KEYWORDS: &[&str] = &[
    "token", "credential", "secret", "password", "passwd",
    "api_key", "apikey", "access_key", "private_key",
    "bearer", "refresh_token", "auth_token",
];

/// 内核缓存
pub struct KernelCache {
    entries: Mutex<HashMap<String, CacheEntry>>,
    config: Mutex<CacheConfig>,
    locked: Mutex<bool>,
    // 统计
    hit_count: Mutex<u64>,
    miss_count: Mutex<u64>,
    eviction_count: Mutex<u64>,
    expired_count: Mutex<u64>,
    rejected_too_large: Mutex<u64>,
    rejected_credential: Mutex<u64>,
}

impl KernelCache {
    pub fn new(config: CacheConfig) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            config: Mutex::new(config),
            locked: Mutex::new(false),
            hit_count: Mutex::new(0),
            miss_count: Mutex::new(0),
            eviction_count: Mutex::new(0),
            expired_count: Mutex::new(0),
            rejected_too_large: Mutex::new(0),
            rejected_credential: Mutex::new(0),
        }
    }

    pub fn production() -> Self {
        Self::new(CacheConfig::production())
    }

    /// 检查值是否包含凭证（对齐 Scrubber::contains_sensitive）
    fn contains_credential(key: &str, value: &[u8]) -> bool {
        let key_lower = key.to_lowercase();
        for kw in CREDENTIAL_KEYWORDS {
            if key_lower.contains(kw) {
                return true;
            }
        }
        // 检查值中的 Bearer 模式
        if value.len() >= 7 {
            let val_str = String::from_utf8_lossy(value);
            let val_lower = val_str.to_lowercase();
            for kw in CREDENTIAL_KEYWORDS {
                if val_lower.contains(kw) {
                    return true;
                }
            }
        }
        false
    }

    /// 存入缓存
    ///
    /// 防过长检查 → 凭证检测 → 容量检查（LRU 淘汰）→ 存储
    pub fn put(&self, key: &str, value: &[u8], tier: CacheTier, ttl_secs: Option<u64>) -> Result<(), CacheError> {
        if *self.locked.lock().unwrap() {
            return Err(CacheError::Locked);
        }

        let config = self.config.lock().unwrap().clone();

        // 1. Key 长度检查
        if key.len() > config.max_key_len {
            return Err(CacheError::KeyTooLong {
                actual: key.len(),
                max: config.max_key_len,
            });
        }

        // 2. 值长度检查（防过长）
        if value.len() > config.max_entry_bytes {
            *self.rejected_too_large.lock().unwrap() += 1;
            return Err(CacheError::EntryTooLarge {
                actual: value.len(),
                max: config.max_entry_bytes,
            });
        }

        // 3. 凭证检测
        if config.reject_credentials && Self::contains_credential(key, value) {
            *self.rejected_credential.lock().unwrap() += 1;
            return Err(CacheError::CredentialRejected);
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let ttl = ttl_secs.unwrap_or(config.default_ttl_secs);
        let expires_at = now + ttl;

        let mut entries = self.entries.lock().unwrap();

        // 4. 容量检查 + LRU 淘汰
        if entries.len() >= config.capacity && !entries.contains_key(key) {
            self.evict_lru(&mut entries, &config);
        }

        // 如果仍然满了
        if entries.len() >= config.capacity && !entries.contains_key(key) {
            return Err(CacheError::CacheFull);
        }

        let entry = CacheEntry {
            value: value.to_vec(),
            tier,
            created_at: now,
            expires_at,
            last_accessed: now,
            access_count: 0,
            size_bytes: value.len(),
            zeroized: false,
        };

        entries.insert(key.to_string(), entry);
        Ok(())
    }

    /// 读取缓存
    ///
    /// 过期检查 → 更新访问时间 → 返回值
    pub fn get(&self, key: &str) -> Result<Vec<u8>, CacheError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut entries = self.entries.lock().unwrap();

        let entry = entries.get_mut(key).ok_or(CacheError::NotFound)?;

        // 过期检查
        if now > entry.expires_at {
            // 零化并移除
            for byte in entry.value.iter_mut() {
                *byte = ZEROIZE;
            }
            entry.zeroized = true;
            drop(entries.remove(key));
            *self.expired_count.lock().unwrap() += 1;
            *self.miss_count.lock().unwrap() += 1;
            return Err(CacheError::Expired);
        }

        // 更新访问
        entry.last_accessed = now;
        entry.access_count += 1;
        *self.hit_count.lock().unwrap() += 1;

        Ok(entry.value.clone())
    }

    /// 读取缓存元数据（不返回值）
    pub fn peek(&self, key: &str) -> Option<CacheEntryMeta> {
        let entries = self.entries.lock().unwrap();
        let entry = entries.get(key)?;
        Some(CacheEntryMeta {
            tier: entry.tier,
            created_at: entry.created_at,
            expires_at: entry.expires_at,
            last_accessed: entry.last_accessed,
            access_count: entry.access_count,
            size_bytes: entry.size_bytes,
        })
    }

    /// 删除条目（零化后移除）
    pub fn remove(&self, key: &str) -> Result<bool, CacheError> {
        let mut entries = self.entries.lock().unwrap();
        let entry = entries.remove(key).ok_or(CacheError::NotFound)?;
        // Drop 自动零化
        drop(entry);
        Ok(true)
    }

    /// LRU 淘汰 — 淘汰优先级最高 + 最久未访问的条目
    fn evict_lru(&self, entries: &mut HashMap<String, CacheEntry>, _config: &CacheConfig) {
        if entries.is_empty() {
            return;
        }

        // 找到淘汰候选：优先淘汰 McpCall > EdgeProxy > PluginData > ApiResponse > System
        // 同优先级中淘汰 last_accessed 最小的
        let mut best_key: Option<String> = None;
        let mut best_priority = 0u8;
        let mut best_time = u64::MAX;

        for (key, entry) in entries.iter() {
            let priority = entry.tier.eviction_priority();
            if priority > best_priority
                || (priority == best_priority && entry.last_accessed < best_time)
            {
                best_priority = priority;
                best_time = entry.last_accessed;
                best_key = Some(key.clone());
            }
        }

        if let Some(key) = best_key {
            if let Some(entry) = entries.remove(&key) {
                drop(entry); // Drop 零化
                *self.eviction_count.lock().unwrap() += 1;
            }
        }
    }

    /// 清理所有过期条目
    pub fn cleanup_expired(&self) -> usize {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        entries.retain(|_, e| {
            if now > e.expires_at {
                // Drop 会零化
                false
            } else {
                true
            }
        });
        let removed = before - entries.len();
        *self.expired_count.lock().unwrap() += removed as u64;
        removed
    }

    /// 清空所有缓存（零化后清空）
    pub fn clear(&self) -> usize {
        let mut entries = self.entries.lock().unwrap();
        let count = entries.len();
        entries.clear(); // 每个 Drop 零化
        count
    }

    /// 锁定缓存（禁止写入）
    pub fn lock(&self) {
        *self.locked.lock().unwrap() = true;
    }

    /// 解锁缓存
    pub fn unlock(&self) {
        *self.locked.lock().unwrap() = false;
    }

    /// 切换配置（运行时调整容量/TTL）
    pub fn switch_config(&self, config: CacheConfig) {
        *self.config.lock().unwrap() = config;
    }

    /// 获取当前配置
    pub fn config(&self) -> CacheConfig {
        self.config.lock().unwrap().clone()
    }

    /// 条目数
    pub fn count(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    /// 总字节数
    pub fn total_bytes(&self) -> usize {
        self.entries.lock().unwrap().values().map(|e| e.size_bytes).sum()
    }

    /// 缓存统计
    pub fn stats(&self) -> CacheStats {
        let entries = self.entries.lock().unwrap();
        let config = self.config.lock().unwrap();
        CacheStats {
            total_entries: entries.len(),
            total_bytes: entries.values().map(|e| e.size_bytes).sum(),
            capacity: config.capacity,
            hit_count: *self.hit_count.lock().unwrap(),
            miss_count: *self.miss_count.lock().unwrap(),
            eviction_count: *self.eviction_count.lock().unwrap(),
            expired_count: *self.expired_count.lock().unwrap(),
            rejected_too_large: *self.rejected_too_large.lock().unwrap(),
            rejected_credential: *self.rejected_credential.lock().unwrap(),
        }
    }

    /// 按分类统计
    pub fn stats_by_tier(&self) -> serde_json::Value {
        let entries = self.entries.lock().unwrap();
        let mut by_tier: HashMap<&str, (usize, usize)> = HashMap::new();
        for entry in entries.values() {
            let (count, bytes) = by_tier.entry(entry.tier.code()).or_insert((0, 0));
            *count += 1;
            *bytes += entry.size_bytes;
        }
        serde_json::json!(by_tier)
    }

    /// 安全关闭 — 零化所有缓存
    pub fn secure_shutdown(&self) -> usize {
        self.clear()
    }
}

/// 缓存条目元数据（不含值）
#[derive(Debug, Clone)]
pub struct CacheEntryMeta {
    pub tier: CacheTier,
    pub created_at: u64,
    pub expires_at: u64,
    pub last_accessed: u64,
    pub access_count: u64,
    pub size_bytes: usize,
}

impl CacheEntryMeta {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "tier": self.tier.code(),
            "created_at": self.created_at,
            "expires_at": self.expires_at,
            "last_accessed": self.last_accessed,
            "access_count": self.access_count,
            "size_bytes": self.size_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_and_get() {
        let cache = KernelCache::production();
        cache.put("key1", b"value1", CacheTier::ApiResponse, None).unwrap();
        let val = cache.get("key1").unwrap();
        assert_eq!(val, b"value1");
    }

    #[test]
    fn rejects_too_large_entry() {
        let cache = KernelCache::new(CacheConfig {
            max_entry_bytes: 100,
            ..Default::default()
        });
        let big_value = vec![0u8; 200];
        let result = cache.put("big", &big_value, CacheTier::ApiResponse, None);
        assert_eq!(result.unwrap_err(), CacheError::EntryTooLarge { actual: 200, max: 100 });
    }

    #[test]
    fn rejects_credential() {
        let cache = KernelCache::production();
        let result = cache.put("token", b"abc123", CacheTier::ApiResponse, None);
        assert_eq!(result.unwrap_err(), CacheError::CredentialRejected);
    }

    #[test]
    fn rejects_credential_in_value() {
        let cache = KernelCache::production();
        let result = cache.put("data", b"Bearer secret_token_here", CacheTier::ApiResponse, None);
        assert_eq!(result.unwrap_err(), CacheError::CredentialRejected);
    }

    #[test]
    fn expires_after_ttl() {
        let cache = KernelCache::production();
        cache.put("temp", b"val", CacheTier::ApiResponse, Some(0)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert_eq!(cache.get("temp").unwrap_err(), CacheError::Expired);
    }

    #[test]
    fn lru_eviction() {
        let cache = KernelCache::new(CacheConfig {
            capacity: 2,
            ..Default::default()
        });
        cache.put("a", b"1", CacheTier::McpCall, None).unwrap();
        cache.put("b", b"2", CacheTier::System, None).unwrap();
        // 容量满，插入第三个 — 应淘汰 McpCall（优先级最高）
        cache.put("c", b"3", CacheTier::System, None).unwrap();
        assert_eq!(cache.get("a").unwrap_err(), CacheError::NotFound);
        assert!(cache.get("b").is_ok());
        assert!(cache.get("c").is_ok());
    }

    #[test]
    fn remove_zeroizes() {
        let cache = KernelCache::production();
        cache.put("rm", b"sensitive", CacheTier::ApiResponse, None).unwrap();
        assert!(cache.remove("rm").unwrap());
        assert_eq!(cache.count(), 0);
    }

    #[test]
    fn locked_rejects_writes() {
        let cache = KernelCache::production();
        cache.lock();
        assert_eq!(
            cache.put("k", b"v", CacheTier::ApiResponse, None).unwrap_err(),
            CacheError::Locked
        );
    }

    #[test]
    fn clear_zeroizes_all() {
        let cache = KernelCache::production();
        cache.put("a", b"1", CacheTier::ApiResponse, None).unwrap();
        cache.put("b", b"2", CacheTier::PluginData, None).unwrap();
        let count = cache.clear();
        assert_eq!(count, 2);
        assert_eq!(cache.count(), 0);
    }

    #[test]
    fn hit_rate_tracking() {
        let cache = KernelCache::production();
        cache.put("k", b"v", CacheTier::ApiResponse, None).unwrap();
        cache.get("k").unwrap(); // hit
        cache.get("k").unwrap(); // hit
        let _ = cache.get("miss"); // miss
        let stats = cache.stats();
        assert_eq!(stats.hit_count, 2);
        assert_eq!(stats.miss_count, 1);
    }

    #[test]
    fn key_too_long_rejected() {
        let cache = KernelCache::new(CacheConfig {
            max_key_len: 10,
            ..Default::default()
        });
        let long_key = "x".repeat(20);
        assert_eq!(
            cache.put(&long_key, b"v", CacheTier::ApiResponse, None).unwrap_err(),
            CacheError::KeyTooLong { actual: 20, max: 10 }
        );
    }

    #[test]
    fn lockdown_config_is_restrictive() {
        let config = CacheConfig::lockdown();
        assert!(config.capacity <= 32);
        assert!(config.default_ttl_secs <= 15);
        assert!(config.max_entry_bytes <= 16 * 1024);
    }
}
