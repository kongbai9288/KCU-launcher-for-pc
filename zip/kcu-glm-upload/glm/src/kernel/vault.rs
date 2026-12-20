//! 安全凭证金库 — 凭证安全存储，Drop 时零化内存
//!
//! 对齐 `core::consent` 的凭证管理原则和 `Transport::local_only()` 约束。
//! 金库中的凭证值：
//! - 不出现在日志中
//! - 不出现在 API 响应中
//! - 不出现在 panic 消息中
//! - 在 Drop 时被零化
//!
//! 署名: GLM

use std::sync::Mutex;
use std::collections::HashMap;

/// 凭证类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialKind {
    /// Owner Token（主认证 Token）
    OwnerToken,
    /// 插件 Token
    PluginToken,
    /// 确认 Token
    ConfirmToken,
    /// API 密钥
    ApiKey,
    /// 密码
    Password,
    /// 会话 ID
    SessionId,
    /// 自定义
    Custom,
}

impl CredentialKind {
    pub fn code(&self) -> &'static str {
        match self {
            CredentialKind::OwnerToken => "owner_token",
            CredentialKind::PluginToken => "plugin_token",
            CredentialKind::ConfirmToken => "confirm_token",
            CredentialKind::ApiKey => "api_key",
            CredentialKind::Password => "password",
            CredentialKind::SessionId => "session_id",
            CredentialKind::Custom => "custom",
        }
    }
}

/// 金库条目
#[derive(Debug, Clone)]
pub struct VaultEntry {
    /// 条目 ID（唯一标识）
    pub id: String,
    /// 凭证类型
    pub kind: CredentialKind,
    /// 关联的 actor（对齐 AuthContext::actor_id）
    pub actor_id: String,
    /// 创建时间戳
    pub created_at: u64,
    /// 过期时间戳（None = 永不过期）
    pub expires_at: Option<u64>,
    /// 是否已被擦除
    pub zeroized: bool,
}

impl VaultEntry {
    /// 安全序列化 — 不包含凭证值
    pub fn to_safe_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "kind": self.kind.code(),
            "actor_id": self.actor_id,
            "created_at": self.created_at,
            "expires_at": self.expires_at,
            "zeroized": self.zeroized,
        })
    }
}

/// 金库错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// 金库已满
    VaultFull,
    /// 条目不存在
    NotFound,
    /// 条目已过期
    Expired,
    /// 金库被锁定
    Locked,
    /// 条目已被零化
    AlreadyZeroized,
}

impl VaultError {
    pub fn code(&self) -> &'static str {
        match self {
            VaultError::VaultFull => "vault_full",
            VaultError::NotFound => "not_found",
            VaultError::Expired => "expired",
            VaultError::Locked => "locked",
            VaultError::AlreadyZeroized => "already_zeroized",
        }
    }
}

/// 内部条目（含凭证值，不暴露）
struct InternalEntry {
    metadata: VaultEntry,
    /// 凭证值 — 存储为字节向量以便零化
    value: Vec<u8>,
}

impl Drop for InternalEntry {
    fn drop(&mut self) {
        // 零化内存
        for byte in self.value.iter_mut() {
            *byte = crate::kernel::ZEROIZE_FILL;
        }
        self.metadata.zeroized = true;
    }
}

/// 安全凭证金库
///
/// 所有凭证值存储在内部，仅通过 ID 引用。
/// API 层和日志层永远无法直接访问凭证值。
pub struct CredentialVault {
    entries: Mutex<HashMap<String, InternalEntry>>,
    locked: Mutex<bool>,
}

impl CredentialVault {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            locked: Mutex::new(false),
        }
    }

    /// 存入凭证（返回条目 ID）
    pub fn store(
        &self,
        kind: CredentialKind,
        actor_id: &str,
        value: &str,
        ttl_secs: Option<u64>,
    ) -> Result<String, VaultError> {
        if *self.locked.lock().unwrap() {
            return Err(VaultError::Locked);
        }

        let mut entries = self.entries.lock().unwrap();
        if entries.len() >= crate::kernel::MAX_VAULT_ENTRIES {
            return Err(VaultError::VaultFull);
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let id = format!("vault_{:x}_{}", now, entries.len());

        let metadata = VaultEntry {
            id: id.clone(),
            kind,
            actor_id: actor_id.to_string(),
            created_at: now,
            expires_at: ttl_secs.map(|ttl| now + ttl),
            zeroized: false,
        };

        // 将凭证值转为字节并存储（Drop 时零化）
        let value_bytes = value.as_bytes().to_vec();

        entries.insert(id.clone(), InternalEntry {
            metadata,
            value: value_bytes,
        });

        Ok(id)
    }

    /// 验证凭证（不返回值，仅返回 true/false）
    ///
    /// 对齐 `TokenStore::authenticate` — 验证时不暴露原始值。
    pub fn verify(&self, id: &str, expected_value: &str) -> Result<bool, VaultError> {
        if *self.locked.lock().unwrap() {
            return Err(VaultError::Locked);
        }

        let mut entries = self.entries.lock().unwrap();
        let entry = entries.get_mut(id).ok_or(VaultError::NotFound)?;

        if entry.metadata.zeroized {
            return Err(VaultError::AlreadyZeroized);
        }

        // 检查过期
        if let Some(exp) = entry.metadata.expires_at {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now > exp {
                // 零化并移除
                entry.value.fill(crate::kernel::ZEROIZE_FILL);
                entry.metadata.zeroized = true;
                return Err(VaultError::Expired);
            }
        }

        // 常量时间比较（防止时序攻击）
        let expected_bytes = expected_value.as_bytes();
        let result = constant_time_eq(&entry.value, expected_bytes);

        Ok(result)
    }

    /// 零化并移除条目
    pub fn revoke(&self, id: &str) -> Result<bool, VaultError> {
        if *self.locked.lock().unwrap() {
            return Err(VaultError::Locked);
        }

        let mut entries = self.entries.lock().unwrap();
        let entry = entries.remove(id).ok_or(VaultError::NotFound)?;
        // Drop 自动零化
        drop(entry);
        Ok(true)
    }

    /// 列出所有条目（不含凭证值）
    pub fn list(&self) -> Vec<VaultEntry> {
        let entries = self.entries.lock().unwrap();
        entries.values().map(|e| e.metadata.clone()).collect()
    }

    /// 获取单个条目元数据（不含凭证值）
    pub fn get(&self, id: &str) -> Option<VaultEntry> {
        let entries = self.entries.lock().unwrap();
        entries.get(id).map(|e| e.metadata.clone())
    }

    /// 条目数
    pub fn count(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    /// 锁定金库（禁止写入）
    pub fn lock(&self) {
        *self.locked.lock().unwrap() = true;
    }

    /// 解锁金库
    pub fn unlock(&self) {
        *self.locked.lock().unwrap() = false;
    }

    /// 安全关闭 — 零化所有凭证
    ///
    /// 在程序退出前调用，确保所有凭证内存被擦除。
    pub fn secure_shutdown(&self) -> usize {
        let mut entries = self.entries.lock().unwrap();
        let count = entries.len();
        // 清空 HashMap — 每个 InternalEntry 的 Drop 会零化
        entries.clear();
        count
    }

    /// 清理过期条目
    pub fn cleanup_expired(&self) -> usize {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        entries.retain(|_, e| {
            if let Some(exp) = e.metadata.expires_at {
                if now > exp {
                    return false; // Drop 会零化
                }
            }
            true
        });
        before - entries.len()
    }
}

impl Default for CredentialVault {
    fn default() -> Self {
        Self::new()
    }
}

/// 常量时间比较（防止时序攻击）
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        result |= x ^ y;
    }
    result == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_verify() {
        let vault = CredentialVault::new();
        let id = vault.store(CredentialKind::OwnerToken, "owner", "secret123", None).unwrap();
        assert!(vault.verify(&id, "secret123").unwrap());
        assert!(!vault.verify(&id, "wrong").unwrap());
    }

    #[test]
    fn revoke_zeroizes() {
        let vault = CredentialVault::new();
        let id = vault.store(CredentialKind::ApiKey, "p1", "key123", None).unwrap();
        assert!(vault.revoke(&id).unwrap());
        // 验证已删除
        assert_eq!(vault.count(), 0);
    }

    #[test]
    fn expired_entries_removed() {
        let vault = CredentialVault::new();
        let id = vault.store(CredentialKind::PluginToken, "p1", "tok", Some(0)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert_eq!(vault.verify(&id, "tok").unwrap_err(), VaultError::Expired);
    }

    #[test]
    fn list_does_not_expose_values() {
        let vault = CredentialVault::new();
        vault.store(CredentialKind::Password, "user", "mypassword", None).unwrap();
        let list = vault.list();
        assert_eq!(list.len(), 1);
        // 元数据不包含值
        let json = list[0].to_safe_json().to_string();
        assert!(!json.contains("mypassword"));
    }

    #[test]
    fn secure_shutdown_zeroizes_all() {
        let vault = CredentialVault::new();
        vault.store(CredentialKind::OwnerToken, "owner", "t1", None).unwrap();
        vault.store(CredentialKind::ApiKey, "p1", "k1", None).unwrap();
        let count = vault.secure_shutdown();
        assert_eq!(count, 2);
        assert_eq!(vault.count(), 0);
    }

    #[test]
    fn locked_vault_rejects_writes() {
        let vault = CredentialVault::new();
        vault.lock();
        assert_eq!(
            vault.store(CredentialKind::OwnerToken, "o", "v", None).unwrap_err(),
            VaultError::Locked
        );
    }

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn vault_full_at_limit() {
        let vault = CredentialVault::new();
        for i in 0..crate::kernel::MAX_VAULT_ENTRIES {
            vault.store(CredentialKind::Custom, "a", &format!("v{}", i), None).unwrap();
        }
        assert_eq!(
            vault.store(CredentialKind::Custom, "a", "overflow", None).unwrap_err(),
            VaultError::VaultFull
        );
    }
}
