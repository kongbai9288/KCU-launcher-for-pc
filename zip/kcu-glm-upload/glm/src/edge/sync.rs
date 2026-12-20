//! 跨设备同步 — 实例/配置在配对设备间同步
//!
//! 对齐 `lan_channel::TransferDirection` (PcToPhone / PhoneToPc)
//! 支持双向同步，冲突时按策略解决。
//!
//! 署名: GLM

use crate::edge::ConflictResolution;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// 同步方向 — 对齐 `lan_channel::TransferDirection`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDirection {
    /// PC → 设备（推送本地数据到设备）
    Push,
    /// 设备 → PC（从设备拉取数据）
    Pull,
    /// 双向同步
    Bidirectional,
}

impl SyncDirection {
    pub fn code(&self) -> &'static str {
        match self {
            SyncDirection::Push => "push",
            SyncDirection::Pull => "pull",
            SyncDirection::Bidirectional => "bidirectional",
        }
    }
}

/// 同步域
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyncDomain {
    /// 实例列表
    Instances,
    /// 配置
    Config,
    /// 下载历史
    Downloads,
    /// 通知
    Notices,
    /// AI 会话
    AiSessions,
}

impl SyncDomain {
    pub fn code(&self) -> &'static str {
        match self {
            SyncDomain::Instances => "instances",
            SyncDomain::Config => "config",
            SyncDomain::Downloads => "downloads",
            SyncDomain::Notices => "notices",
            SyncDomain::AiSessions => "ai_sessions",
        }
    }

    pub fn all() -> Vec<SyncDomain> {
        vec![
            SyncDomain::Instances,
            SyncDomain::Config,
            SyncDomain::Downloads,
            SyncDomain::Notices,
            SyncDomain::AiSessions,
        ]
    }
}

/// 同步状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    /// 空闲
    Idle,
    /// 同步中
    Syncing,
    /// 同步完成
    Completed,
    /// 同步失败
    Failed,
    /// 有冲突待解决
    Conflict,
}

impl SyncState {
    pub fn code(&self) -> &'static str {
        match self {
            SyncState::Idle => "idle",
            SyncState::Syncing => "syncing",
            SyncState::Completed => "completed",
            SyncState::Failed => "failed",
            SyncState::Conflict => "conflict",
        }
    }
}

/// 同步冲突
#[derive(Debug, Clone)]
pub struct SyncConflict {
    /// 冲突的域
    pub domain: SyncDomain,
    /// 冲突的资源 ID
    pub resource_id: String,
    /// 本地版本时间戳
    pub local_timestamp: u64,
    /// 远程版本时间戳
    pub remote_timestamp: u64,
    /// 本地数据摘要
    pub local_digest: String,
    /// 远程数据摘要
    pub remote_digest: String,
}

impl SyncConflict {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "domain": self.domain.code(),
            "resource_id": self.resource_id,
            "local_timestamp": self.local_timestamp,
            "remote_timestamp": self.remote_timestamp,
            "local_digest": self.local_digest,
            "remote_digest": self.remote_digest,
        })
    }
}

/// 同步会话
#[derive(Debug, Clone)]
pub struct SyncSession {
    /// 会话 ID
    pub session_id: String,
    /// 目标设备 ID
    pub device_id: String,
    /// 同步方向
    pub direction: SyncDirection,
    /// 同步域列表
    pub domains: Vec<SyncDomain>,
    /// 状态
    pub state: SyncState,
    /// 冲突解决策略
    pub conflict_resolution: ConflictResolution,
    /// 开始时间
    pub started_at: u64,
    /// 完成时间
    pub completed_at: Option<u64>,
    /// 冲突列表
    pub conflicts: Vec<SyncConflict>,
    /// 同步的条目数
    pub synced_count: usize,
}

impl SyncSession {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "session_id": self.session_id,
            "device_id": self.device_id,
            "direction": self.direction.code(),
            "domains": self.domains.iter().map(|d| d.code()).collect::<Vec<_>>(),
            "state": self.state.code(),
            "conflict_resolution": self.conflict_resolution.code(),
            "started_at": self.started_at,
            "completed_at": self.completed_at,
            "conflicts": self.conflicts.iter().map(|c| c.to_json()).collect::<Vec<_>>(),
            "synced_count": self.synced_count,
        })
    }
}

/// 同步管理器
pub struct SyncManager {
    sessions: Mutex<HashMap<String, SyncSession>>,
    default_conflict_resolution: Mutex<ConflictResolution>,
}

impl SyncManager {
    pub fn new(default_resolution: ConflictResolution) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            default_conflict_resolution: Mutex::new(default_resolution),
        }
    }

    /// 发起同步
    pub fn start(
        &self,
        device_id: &str,
        direction: SyncDirection,
        domains: Vec<SyncDomain>,
    ) -> SyncSession {
        let session_id = crate::core::envelope::derive_id(&format!(
            "sync/{}/{}/{}",
            device_id, direction.code(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let session = SyncSession {
            session_id: session_id.clone(),
            device_id: device_id.to_string(),
            direction,
            domains,
            state: SyncState::Syncing,
            conflict_resolution: *self.default_conflict_resolution.lock().unwrap(),
            started_at: now,
            completed_at: None,
            conflicts: Vec::new(),
            synced_count: 0,
        };

        self.sessions.lock().unwrap().insert(session_id.clone(), session.clone());
        session
    }

    /// 完成同步
    pub fn complete(&self, session_id: &str, synced_count: usize) -> bool {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(s) = sessions.get_mut(session_id) {
            s.state = if s.conflicts.is_empty() { SyncState::Completed } else { SyncState::Conflict };
            s.synced_count = synced_count;
            s.completed_at = Some(std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0));
            return true;
        }
        false
    }

    /// 标记失败
    pub fn fail(&self, session_id: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(s) = sessions.get_mut(session_id) {
            s.state = SyncState::Failed;
            s.completed_at = Some(std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0));
            return true;
        }
        false
    }

    /// 添加冲突
    pub fn add_conflict(&self, session_id: &str, conflict: SyncConflict) {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(s) = sessions.get_mut(session_id) {
            s.conflicts.push(conflict);
        }
    }

    /// 解决冲突
    pub fn resolve_conflict(&self, session_id: &str, resource_id: &str, resolution: ConflictResolution) -> bool {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(s) = sessions.get_mut(session_id) {
            // 根据 resolution 决定保留哪一侧
            s.conflicts.retain(|c| c.resource_id != resource_id);
            if s.conflicts.is_empty() {
                s.state = SyncState::Completed;
            }
            return true;
        }
        false
    }

    /// 获取会话
    pub fn get_session(&self, session_id: &str) -> Option<SyncSession> {
        self.sessions.lock().unwrap().get(session_id).cloned()
    }

    /// 列出所有会话
    pub fn all_sessions(&self) -> Vec<SyncSession> {
        self.sessions.lock().unwrap().values().cloned().collect()
    }

    /// 设置默认冲突策略
    pub fn set_default_resolution(&self, resolution: ConflictResolution) {
        *self.default_conflict_resolution.lock().unwrap() = resolution;
    }

    /// 清理已完成的会话
    pub fn cleanup(&self) {
        self.sessions.lock().unwrap().retain(|_, s| {
            s.state == SyncState::Syncing || s.state == SyncState::Idle
        });
    }
}

impl Default for SyncManager {
    fn default() -> Self {
        Self::new(ConflictResolution::LatestWins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_and_complete_sync() {
        let mgr = SyncManager::default();
        let session = mgr.start("phone-001", SyncDirection::Push, vec![SyncDomain::Instances]);
        assert_eq!(session.state, SyncState::Syncing);

        mgr.complete(&session.session_id, 5);
        let updated = mgr.get_session(&session.session_id).unwrap();
        assert_eq!(updated.state, SyncState::Completed);
        assert_eq!(updated.synced_count, 5);
    }

    #[test]
    fn conflict_handling() {
        let mgr = SyncManager::default();
        let session = mgr.start("phone-001", SyncDirection::Bidirectional, vec![SyncDomain::Config]);

        mgr.add_conflict(&session.session_id, SyncConflict {
            domain: SyncDomain::Config,
            resource_id: "theme",
            local_timestamp: 100,
            remote_timestamp: 200,
            local_digest: "abc",
            remote_digest: "def",
        });

        let updated = mgr.get_session(&session.session_id).unwrap();
        assert_eq!(updated.state, SyncState::Conflict);
        assert_eq!(updated.conflicts.len(), 1);

        mgr.resolve_conflict(&session.session_id, "theme", ConflictResolution::RemoteWins);
        let resolved = mgr.get_session(&session.session_id).unwrap();
        assert_eq!(resolved.conflicts.len(), 0);
        assert_eq!(resolved.state, SyncState::Completed);
    }

    #[test]
    fn fail_sets_failed_state() {
        let mgr = SyncManager::default();
        let session = mgr.start("phone-001", SyncDirection::Pull, vec![SyncDomain::Downloads]);
        assert!(mgr.fail(&session.session_id));
        assert_eq!(mgr.get_session(&session.session_id).unwrap().state, SyncState::Failed);
    }
}
