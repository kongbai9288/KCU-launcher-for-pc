//! API 数据模型 — 请求/响应结构
//!
//! 署名: GLM

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// 统一 API 响应包装
#[derive(Debug, Clone)]
pub struct ApiResponse {
    pub request_id: String,
    pub target: String,
    pub data: Value,
    pub error: Option<String>,
}

impl ApiResponse {
    pub fn ok(target: &str, data: Value) -> Self {
        Self {
            request_id: crate::core::envelope::derive_id(
                &format!("resp/{}/{}", target, std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0))
            ),
            target: target.to_string(),
            data,
            error: None,
        }
    }

    pub fn error(target: &str, msg: &str) -> Self {
        Self {
            request_id: crate::core::envelope::derive_id(
                &format!("err/{}/{}", target, std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0))
            ),
            target: target.to_string(),
            data: Value::Null,
            error: Some(msg.to_string()),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("request_id".to_string(), Value::String(self.request_id.clone()));
        m.insert("kind".to_string(), Value::String("Response".to_string()));
        m.insert("target".to_string(), Value::String(self.target.clone()));
        m.insert("data".to_string(), self.data.clone());
        m.insert("error".to_string(), self.error.clone().map(Value::String).unwrap_or(Value::Null));
        Value::Object(m)
    }
}

/// 统一 API 请求结构
#[derive(Debug, Clone)]
pub struct ApiRequest {
    pub method: String,
    pub path: String,
    pub body: Value,
    pub query: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
}

/// 分页查询参数
#[derive(Debug, Clone)]
pub struct PageQuery {
    pub page: u32,
    pub page_size: u32,
}

impl Default for PageQuery {
    fn default() -> Self {
        Self { page: 1, page_size: 20 }
    }
}

impl PageQuery {
    pub fn from_query(query: &BTreeMap<String, String>) -> Self {
        Self {
            page: query.get("page").and_then(|s| s.parse().ok()).unwrap_or(1),
            page_size: query.get("page_size").and_then(|s| s.parse().ok()).unwrap_or(20),
        }
    }

    pub fn offset(&self) -> u32 {
        (self.page.saturating_sub(1)) * self.page_size
    }
}

/// 分页结果
#[derive(Debug, Clone)]
pub struct PageResult<T: Clone> {
    pub items: Vec<T>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
}

impl<T: Clone> PageResult<T> {
    pub fn new(items: Vec<T>, total: u64, query: &PageQuery) -> Self {
        Self {
            items,
            total,
            page: query.page,
            page_size: query.page_size,
        }
    }

    pub fn to_json(&self, item_to_json: impl Fn(&T) -> Value) -> Value {
        serde_json::json!({
            "items": self.items.iter().map(&item_to_json).collect::<Vec<_>>(),
            "total": self.total,
            "page": self.page,
            "page_size": self.page_size,
        })
    }
}

/// 实例模型
#[derive(Debug, Clone)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: String,
    pub status: InstanceStatus,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceStatus {
    Idle,
    Launching,
    Running,
    Stopped,
    Error,
}

impl InstanceStatus {
    pub fn code(&self) -> &'static str {
        match self {
            InstanceStatus::Idle => "idle",
            InstanceStatus::Launching => "launching",
            InstanceStatus::Running => "running",
            InstanceStatus::Stopped => "stopped",
            InstanceStatus::Error => "error",
        }
    }
}

impl Instance {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "name": self.name,
            "version": self.version,
            "status": self.status.code(),
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        })
    }
}

/// 插件模型
#[derive(Debug, Clone)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub provider: String,
    pub certified: bool,
    pub loaded: bool,
    pub capabilities: Vec<String>,
}

impl Plugin {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "name": self.name,
            "version": self.version,
            "provider": self.provider,
            "certified": self.certified,
            "loaded": self.loaded,
            "capabilities": self.capabilities,
        })
    }
}

/// 下载任务模型
#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub status: DownloadStatus,
    pub progress: f64,
    pub size: u64,
    pub downloaded: u64,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    Pending,
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn code(&self) -> &'static str {
        match self {
            DownloadStatus::Pending => "pending",
            DownloadStatus::Downloading => "downloading",
            DownloadStatus::Completed => "completed",
            DownloadStatus::Failed => "failed",
            DownloadStatus::Cancelled => "cancelled",
        }
    }
}

impl DownloadTask {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "url": self.url,
            "filename": self.filename,
            "status": self.status.code(),
            "progress": self.progress,
            "size": self.size,
            "downloaded": self.downloaded,
            "created_at": self.created_at,
        })
    }
}

/// 更新检查结果
#[derive(Debug, Clone)]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_notes: String,
    pub verified: bool,
}

impl UpdateCheck {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "current_version": self.current_version,
            "latest_version": self.latest_version,
            "has_update": self.has_update,
            "release_notes": self.release_notes,
            "verified": self.verified,
        })
    }
}

/// 通知模型
#[derive(Debug, Clone)]
pub struct Notice {
    pub id: String,
    pub title: String,
    pub body: String,
    pub level: NoticeLevel,
    pub read: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

impl NoticeLevel {
    pub fn code(&self) -> &'static str {
        match self {
            NoticeLevel::Info => "info",
            NoticeLevel::Warning => "warning",
            NoticeLevel::Error => "error",
        }
    }
}

impl Notice {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "title": self.title,
            "body": self.body,
            "level": self.level.code(),
            "read": self.read,
            "created_at": self.created_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_response_ok_has_data() {
        let r = ApiResponse::ok("test", Value::String("hello".to_string()));
        assert!(r.error.is_none());
        let j = r.to_json();
        assert_eq!(j["data"], "hello");
        assert_eq!(j["error"], Value::Null);
    }

    #[test]
    fn api_response_error_has_message() {
        let r = ApiResponse::error("test", "E01");
        assert!(r.error.is_some());
        let j = r.to_json();
        assert_eq!(j["data"], Value::Null);
        assert_eq!(j["error"], "E01");
    }

    #[test]
    fn page_query_defaults() {
        let q = PageQuery::default();
        assert_eq!(q.page, 1);
        assert_eq!(q.page_size, 20);
        assert_eq!(q.offset(), 0);
    }

    #[test]
    fn page_query_offset() {
        let q = PageQuery { page: 3, page_size: 10 };
        assert_eq!(q.offset(), 20);
    }
}
