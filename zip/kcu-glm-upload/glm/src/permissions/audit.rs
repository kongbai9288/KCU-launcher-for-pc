//! 权限审计 — 记录所有权限使用和变更（对齐 Android AppOps）
//!
//! 每次权限检查、授予、撤销、拒绝都记录审计条目。
//! 审计日志有上限，超出时移除最旧条目（FIFO）。
//!
//! 署名: GLM

use crate::permissions::MAX_AUDIT_ENTRIES;
use std::sync::Mutex;
use std::collections::VecDeque;

/// 审计动作类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditAction {
    /// 权限检查（运行时）
    Check,
    /// 权限授予
    Grant,
    /// 权限撤销
    Revoke,
    /// 权限拒绝（用户拒绝请求）
    Deny,
    /// 运行时请求发起
    Request,
    /// Manifest 注册
    Register,
    /// API 调用被权限阻止
    Blocked,
}

impl AuditAction {
    pub fn code(&self) -> &'static str {
        match self {
            AuditAction::Check => "check",
            AuditAction::Grant => "grant",
            AuditAction::Revoke => "revoke",
            AuditAction::Deny => "deny",
            AuditAction::Request => "request",
            AuditAction::Register => "register",
            AuditAction::Blocked => "blocked",
        }
    }
}

/// 审计条目
#[derive(Debug, Clone)]
pub struct AuditEntry {
    /// 序号
    pub seq: u64,
    /// 时间戳（Unix 纳秒）
    pub timestamp: u64,
    /// 动作
    pub action: AuditAction,
    /// 插件 ID
    pub plugin_id: String,
    /// 权限 ID
    pub permission_id: String,
    /// API 目标（如果关联）
    pub api_target: Option<String>,
    /// 结果（granted/denied/blocked 等）
    pub result: String,
    /// 操作者（owner / plugin-self / system）
    pub actor: String,
}

impl AuditEntry {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "seq": self.seq,
            "timestamp": self.timestamp,
            "action": self.action.code(),
            "plugin_id": self.plugin_id,
            "permission_id": self.permission_id,
            "api_target": self.api_target,
            "result": self.result,
            "actor": self.actor,
        })
    }
}

/// 审计日志
pub struct AuditLog {
    entries: Mutex<VecDeque<AuditEntry>>,
    seq: Mutex<u64>,
}

impl AuditLog {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES)),
            seq: Mutex::new(0),
        }
    }

    /// 记录审计条目
    pub fn log(
        &self,
        action: AuditAction,
        plugin_id: &str,
        permission_id: &str,
        api_target: Option<&str>,
        result: &str,
        actor: &str,
    ) {
        let mut seq = self.seq.lock().unwrap();
        *seq += 1;
        let n = *seq;
        drop(seq);

        let entry = AuditEntry {
            seq: n,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0),
            action,
            plugin_id: plugin_id.to_string(),
            permission_id: permission_id.to_string(),
            api_target: api_target.map(|s| s.to_string()),
            result: result.to_string(),
            actor: actor.to_string(),
        };

        let mut entries = self.entries.lock().unwrap();
        if entries.len() >= MAX_AUDIT_ENTRIES {
            entries.pop_front();
        }
        entries.push_back(entry);
    }

    /// 获取所有审计条目
    pub fn all(&self) -> Vec<AuditEntry> {
        self.entries.lock().unwrap().iter().cloned().collect()
    }

    /// 按插件过滤
    pub fn by_plugin(&self, plugin_id: &str) -> Vec<AuditEntry> {
        self.entries.lock().unwrap()
            .iter()
            .filter(|e| e.plugin_id == plugin_id)
            .cloned()
            .collect()
    }

    /// 按动作过滤
    pub fn by_action(&self, action: AuditAction) -> Vec<AuditEntry> {
        self.entries.lock().unwrap()
            .iter()
            .filter(|e| e.action == action)
            .cloned()
            .collect()
    }

    /// 获取最近的 N 条
    pub fn recent(&self, n: usize) -> Vec<AuditEntry> {
        self.entries.lock().unwrap()
            .iter()
            .rev()
            .take(n)
            .cloned()
            .collect()
    }

    /// 条目数量
    pub fn count(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    /// 统计摘要
    pub fn summary(&self) -> serde_json::Value {
        let entries = self.entries.lock().unwrap();
        let mut counts = std::collections::BTreeMap::new();
        for e in entries.iter() {
            *counts.entry(e.action.code()).or_insert(0u64) += 1;
        }
        serde_json::json!({
            "total": entries.len(),
            "by_action": counts,
        })
    }

    /// 清空
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_and_retrieve() {
        let log = AuditLog::new();
        log.log(AuditAction::Grant, "p1", "perm.network.read", None, "granted", "owner");
        log.log(AuditAction::Check, "p1", "perm.network.download", Some("download.create"), "denied", "system");
        assert_eq!(log.count(), 2);
    }

    #[test]
    fn filter_by_plugin() {
        let log = AuditLog::new();
        log.log(AuditAction::Grant, "p1", "perm.a", None, "granted", "owner");
        log.log(AuditAction::Deny, "p2", "perm.b", None, "denied", "user");
        assert_eq!(log.by_plugin("p1").len(), 1);
        assert_eq!(log.by_plugin("p2").len(), 1);
        assert_eq!(log.by_plugin("p3").len(), 0);
    }

    #[test]
    fn filter_by_action() {
        let log = AuditLog::new();
        log.log(AuditAction::Grant, "p1", "perm.a", None, "granted", "owner");
        log.log(AuditAction::Deny, "p1", "perm.b", None, "denied", "user");
        log.log(AuditAction::Blocked, "p1", "perm.c", Some("api.x"), "blocked", "system");
        assert_eq!(log.by_action(AuditAction::Grant).len(), 1);
        assert_eq!(log.by_action(AuditAction::Blocked).len(), 1);
    }

    #[test]
    fn recent_n() {
        let log = AuditLog::new();
        for i in 0..10 {
            log.log(AuditAction::Check, "p1", &format!("perm.{}", i), None, "ok", "system");
        }
        assert_eq!(log.recent(3).len(), 3);
        // 最新的应该在前面
        let recent = log.recent(1);
        assert_eq!(recent[0].permission_id, "perm.9");
    }
}
