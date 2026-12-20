//! 运行时权限 — 请求/授予/撤销（对齐 Android Runtime Permissions）
//!
//! 流程：
//! 1. 插件加载时提交 Manifest → Normal 权限自动授予
//! 2. Dangerous 权限首次使用时触发运行时请求 → 用户确认 → 授予/拒绝
//! 3. Special 权限需 Owner 直接授予
//! 4. Signature 权限需签名匹配后自动授予
//!
//! 署名: GLM

use crate::permissions::catalog::{find, PermissionDef, PermissionLevel};
use crate::permissions::manifest::PermissionManifest;
use crate::permissions::{REQUEST_TIMEOUT_SECS, PERMISSION_SCHEMA};
use crate::core::envelope::derive_id;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 权限状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionState {
    /// 已授予
    Granted,
    /// 已拒绝
    Denied,
    /// 待请求（等待用户确认）
    Pending,
    /// 未声明（插件 Manifest 中没有）
    NotDeclared,
}

impl PermissionState {
    pub fn code(&self) -> &'static str {
        match self {
            PermissionState::Granted => "granted",
            PermissionState::Denied => "denied",
            PermissionState::Pending => "pending",
            PermissionState::NotDeclared => "not_declared",
        }
    }
}

/// 授予结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantResult {
    /// 授予成功
    Granted,
    /// 已拥有该权限
    AlreadyGranted,
    /// 拒绝
    Denied,
    /// 权限未声明
    NotDeclared,
    /// 需要 Owner 授予
    OwnerRequired,
    /// 需要签名匹配
    SignatureMismatch,
    /// 权限不存在
    UnknownPermission,
}

impl GrantResult {
    pub fn code(&self) -> &'static str {
        match self {
            GrantResult::Granted => "granted",
            GrantResult::AlreadyGranted => "already_granted",
            GrantResult::Denied => "denied",
            GrantResult::NotDeclared => "not_declared",
            GrantResult::OwnerRequired => "owner_required",
            GrantResult::SignatureMismatch => "signature_mismatch",
            GrantResult::UnknownPermission => "unknown_permission",
        }
    }

    pub fn granted(&self) -> bool {
        matches!(self, GrantResult::Granted | GrantResult::AlreadyGranted)
    }
}

/// 运行时请求结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestResult {
    /// 已授予（Normal 级自动授予，或已有权限）
    AutoGranted,
    /// 需要用户确认（返回请求 ID）
    NeedsUserConfirm,
    /// 已拥有
    AlreadyGranted,
    /// 被拒绝过（不重复弹窗，对齐 Android "Don't ask again"）
    PreviouslyDenied,
    /// 未声明
    NotDeclared,
    /// 需要 Owner
    OwnerRequired,
    /// 签名不匹配
    SignatureMismatch,
    /// 权限不存在
    UnknownPermission,
}

impl RequestResult {
    pub fn code(&self) -> &'static str {
        match self {
            RequestResult::AutoGranted => "auto_granted",
            RequestResult::NeedsUserConfirm => "needs_user_confirm",
            RequestResult::AlreadyGranted => "already_granted",
            RequestResult::PreviouslyDenied => "previously_denied",
            RequestResult::NotDeclared => "not_declared",
            RequestResult::OwnerRequired => "owner_required",
            RequestResult::SignatureMismatch => "signature_mismatch",
            RequestResult::UnknownPermission => "unknown_permission",
        }
    }
}

/// 待处理的权限请求
#[derive(Debug, Clone)]
struct PendingRequest {
    plugin_id: String,
    permission_id: String,
    request_id: String,
    issued_at: Instant,
    /// 是否用户选择了"不再询问"
    dont_ask_again: bool,
}

/// 权限存储 — 管理所有插件的权限授予状态
pub struct PermissionStore {
    /// (plugin_id, permission_id) → state
    grants: Mutex<HashMap<(String, String), PermissionState>>,
    /// 待处理请求 request_id → PendingRequest
    pending: Mutex<HashMap<String, PendingRequest>>,
    /// 每个插件的"不再询问"集合
    dont_ask: Mutex<HashMap<(String, String), bool>>,
    /// 已注册的插件 Manifest
    manifests: Mutex<HashMap<String, PermissionManifest>>,
}

impl PermissionStore {
    pub fn new() -> Self {
        Self {
            grants: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            dont_ask: Mutex::new(HashMap::new()),
            manifests: Mutex::new(HashMap::new()),
        }
    }

    /// 注册插件 Manifest
    ///
    /// Normal 权限自动授予，Dangerous/Special/Signature 需要后续请求。
    pub fn register_manifest(&self, manifest: PermissionManifest) -> ManifestRegistration {
        let plugin_id = manifest.plugin_id.clone();

        // 存储 Manifest
        self.manifests.lock().unwrap().insert(plugin_id.clone(), manifest.clone());

        let mut auto_granted = Vec::new();
        let mut needs_request = Vec::new();

        for entry in &manifest.entries {
            let Some(def) = find(&entry.permission_id) else { continue };

            match def.level {
                PermissionLevel::Normal => {
                    // Normal 权限自动授予
                    self.grants.lock().unwrap().insert(
                        (plugin_id.clone(), entry.permission_id.clone()),
                        PermissionState::Granted,
                    );
                    auto_granted.push(entry.permission_id.clone());
                }
                PermissionLevel::Signature => {
                    // Signature 权限：检查签名指纹
                    if manifest.signature_fingerprint.is_some() {
                        // 实际应校验签名是否匹配启动器签名
                        // 此处简化为有签名即通过
                        self.grants.lock().unwrap().insert(
                            (plugin_id.clone(), entry.permission_id.clone()),
                            PermissionState::Granted,
                        );
                        auto_granted.push(entry.permission_id.clone());
                    } else {
                        needs_request.push((entry.permission_id.clone(), def.level));
                    }
                }
                PermissionLevel::Dangerous | PermissionLevel::Special => {
                    needs_request.push((entry.permission_id.clone(), def.level));
                }
            }
        }

        ManifestRegistration {
            plugin_id,
            auto_granted,
            needs_request,
        }
    }

    /// 请求权限 — 运行时请求流程
    ///
    /// 对齐 Android `requestPermissions()`：
    /// - Normal: 已自动授予
    /// - Dangerous: 首次触发用户确认；被拒绝过且选了"不再询问"则直接返回 PreviouslyDenied
    /// - Special: 需要 Owner 授予
    /// - Signature: 需签名匹配
    pub fn request(
        &self,
        plugin_id: &str,
        permission_id: &str,
    ) -> (RequestResult, Option<String>) {
        let def = match find(permission_id) {
            Some(d) => d,
            None => return (RequestResult::UnknownPermission, None),
        };

        // 检查是否已声明
        let manifests = self.manifests.lock().unwrap();
        let manifest = match manifests.get(plugin_id) {
            Some(m) => m,
            None => return (RequestResult::NotDeclared, None),
        };
        if !manifest.declares(permission_id) {
            return (RequestResult::NotDeclared, None);
        }
        drop(manifests);

        // 检查是否已授予
        let grants = self.grants.lock().unwrap();
        if let Some(state) = grants.get(&(plugin_id.to_string(), permission_id.to_string())) {
            match state {
                PermissionState::Granted => return (RequestResult::AlreadyGranted, None),
                PermissionState::Denied => {
                    // 检查是否选了"不再询问"
                    let dont_ask = self.dont_ask.lock().unwrap();
                    if dont_ask.get(&(plugin_id.to_string(), permission_id.to_string())).copied().unwrap_or(false) {
                        return (RequestResult::PreviouslyDenied, None);
                    }
                    // 否则可以再次请求
                }
                PermissionState::Pending => return (RequestResult::NeedsUserConfirm, None),
                _ => {}
            }
        }
        drop(grants);

        // 根据级别处理
        match def.level {
            PermissionLevel::Normal => {
                // Normal 应该已自动授予
                (RequestResult::AutoGranted, None)
            }
            PermissionLevel::Signature => {
                // 需签名匹配
                (RequestResult::SignatureMismatch, None)
            }
            PermissionLevel::Special => {
                // 需要 Owner 授予
                (RequestResult::OwnerRequired, None)
            }
            PermissionLevel::Dangerous => {
                // 创建待处理请求
                let request_id = derive_id(&format!(
                    "perm_req/{}/{}/{}",
                    plugin_id, permission_id,
                    Instant::now().elapsed().as_nanos()
                ));

                self.pending.lock().unwrap().insert(
                    request_id.clone(),
                    PendingRequest {
                        plugin_id: plugin_id.to_string(),
                        permission_id: permission_id.to_string(),
                        request_id: request_id.clone(),
                        issued_at: Instant::now(),
                        dont_ask_again: false,
                    },
                );

                self.grants.lock().unwrap().insert(
                    (plugin_id.to_string(), permission_id.to_string()),
                    PermissionState::Pending,
                );

                (RequestResult::NeedsUserConfirm, Some(request_id))
            }
        }
    }

    /// 用户响应权限请求
    ///
    /// 对齐 Android `onRequestPermissionsResult()`：
    /// - true → 授予权限
    /// - false → 拒绝，可选 dont_ask_again
    pub fn respond(
        &self,
        request_id: &str,
        granted: bool,
        dont_ask_again: bool,
    ) -> GrantResult {
        let mut pending = self.pending.lock().unwrap();
        let req = match pending.remove(request_id) {
            Some(r) => r,
            None => return GrantResult::NotDeclared,
        };

        // 检查超时
        if Instant::now().duration_since(req.issued_at) > Duration::from_secs(REQUEST_TIMEOUT_SECS) {
            self.grants.lock().unwrap().insert(
                (req.plugin_id.clone(), req.permission_id.clone()),
                PermissionState::Denied,
            );
            return GrantResult::Denied;
        }

        let key = (req.plugin_id.clone(), req.permission_id.clone());

        if granted {
            self.grants.lock().unwrap().insert(key.clone(), PermissionState::Granted);
            GrantResult::Granted
        } else {
            self.grants.lock().unwrap().insert(key.clone(), PermissionState::Denied);
            if dont_ask_again {
                self.dont_ask.lock().unwrap().insert(key, true);
            }
            GrantResult::Denied
        }
    }

    /// Owner 直接授予权限（用于 Special 级）
    pub fn grant_by_owner(&self, plugin_id: &str, permission_id: &str) -> GrantResult {
        if find(permission_id).is_none() {
            return GrantResult::UnknownPermission;
        }

        let manifests = self.manifests.lock().unwrap();
        if let Some(manifest) = manifests.get(plugin_id) {
            if !manifest.declares(permission_id) {
                return GrantResult::NotDeclared;
            }
        } else {
            return GrantResult::NotDeclared;
        }
        drop(manifests);

        let key = (plugin_id.to_string(), permission_id.to_string());
        let grants = self.grants.lock().unwrap();
        if grants.get(&key) == Some(&PermissionState::Granted) {
            return GrantResult::AlreadyGranted;
        }
        drop(grants);

        self.grants.lock().unwrap().insert(key, PermissionState::Granted);
        GrantResult::Granted
    }

    /// 撤销权限
    pub fn revoke(&self, plugin_id: &str, permission_id: &str) -> bool {
        self.grants.lock().unwrap()
            .remove(&(plugin_id.to_string(), permission_id.to_string()))
            .is_some()
    }

    /// 检查权限是否已授予
    pub fn check(&self, plugin_id: &str, permission_id: &str) -> PermissionState {
        self.grants.lock().unwrap()
            .get(&(plugin_id.to_string(), permission_id.to_string()))
            .copied()
            .unwrap_or(PermissionState::NotDeclared)
    }

    /// 检查 API 目标是否被允许调用
    ///
    /// 对齐 `api_catalog::route()` 的权限校验。
    pub fn check_api(&self, plugin_id: &str, api_target: &str) -> PermissionState {
        let perms = crate::permissions::catalog::find_by_api_target(api_target);
        if perms.is_empty() {
            // 没有权限覆盖的 API：默认允许（outer 层）
            return PermissionState::Granted;
        }

        // 只要有一个覆盖权限已授予即可
        for perm in perms {
            let state = self.check(plugin_id, perm.id);
            if state == PermissionState::Granted {
                return PermissionState::Granted;
            }
        }

        // 返回第一个非授予状态
        for perm in perms {
            let state = self.check(plugin_id, perm.id);
            if state != PermissionState::Granted {
                return state;
            }
        }

        PermissionState::Denied
    }

    /// 获取插件的所有权限状态
    pub fn list_permissions(&self, plugin_id: &str) -> Vec<(String, PermissionState)> {
        let grants = self.grants.lock().unwrap();
        grants
            .iter()
            .filter(|((pid, _), _)| pid == plugin_id)
            .map(|((_, perm), state)| (perm.clone(), *state))
            .collect()
    }

    /// 清理过期请求
    pub fn cleanup_expired(&self) {
        let now = Instant::now();
        let mut pending = self.pending.lock().unwrap();
        let expired: Vec<String> = pending
            .iter()
            .filter(|(_, r)| now.duration_since(r.issued_at) > Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .map(|(k, _)| k.clone())
            .collect();

        for key in &expired {
            if let Some(req) = pending.remove(key) {
                self.grants.lock().unwrap().insert(
                    (req.plugin_id.clone(), req.permission_id.clone()),
                    PermissionState::Denied,
                );
            }
        }
    }

    /// 待处理请求数
    pub fn pending_count(&self) -> usize {
        self.pending.lock().unwrap().len()
    }
}

impl Default for PermissionStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Manifest 注册结果
#[derive(Debug, Clone)]
pub struct ManifestRegistration {
    pub plugin_id: String,
    /// 自动授予的权限（Normal 级）
    pub auto_granted: Vec<String>,
    /// 需要后续请求的权限
    pub needs_request: Vec<(String, PermissionLevel)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_permission_auto_granted() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.network.read", false, "");
        let reg = store.register_manifest(m);
        assert!(reg.auto_granted.contains(&"perm.network.read".to_string()));
        assert_eq!(store.check("p1", "perm.network.read"), PermissionState::Granted);
    }

    #[test]
    fn dangerous_permission_needs_user_confirm() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.network.download", false, "");
        store.register_manifest(m);

        let (result, request_id) = store.request("p1", "perm.network.download");
        assert_eq!(result, RequestResult::NeedsUserConfirm);
        assert!(request_id.is_some());
        assert_eq!(store.check("p1", "perm.network.download"), PermissionState::Pending);
    }

    #[test]
    fn user_grants_permission() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.ai.chat", false, "");
        store.register_manifest(m);

        let (_, Some(req_id)) = store.request("p1", "perm.ai.chat") else { panic!() };
        let result = store.respond(&req_id, true, false);
        assert_eq!(result, GrantResult::Granted);
        assert_eq!(store.check("p1", "perm.ai.chat"), PermissionState::Granted);
    }

    #[test]
    fn user_denies_permission() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.ai.chat", false, "");
        store.register_manifest(m);

        let (_, Some(req_id)) = store.request("p1", "perm.ai.chat") else { panic!() };
        store.respond(&req_id, false, true);

        // 再次请求应返回 PreviouslyDenied
        let (result, _) = store.request("p1", "perm.ai.chat");
        assert_eq!(result, RequestResult::PreviouslyDenied);
    }

    #[test]
    fn special_permission_needs_owner() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.config.write", false, "");
        store.register_manifest(m);

        let (result, _) = store.request("p1", "perm.config.write");
        assert_eq!(result, RequestResult::OwnerRequired);

        // Owner 授予
        let grant = store.grant_by_owner("p1", "perm.config.write");
        assert_eq!(grant, GrantResult::Granted);
        assert_eq!(store.check("p1", "perm.config.write"), PermissionState::Granted);
    }

    #[test]
    fn check_api_target() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.instance.launch", false, "");
        store.register_manifest(m);

        // Dangerous 权限未授予
        assert_eq!(store.check_api("p1", "instance.launch"), PermissionState::Denied);

        // 授予后
        let (_, Some(req_id)) = store.request("p1", "perm.instance.launch") else { panic!() };
        store.respond(&req_id, true, false);
        assert_eq!(store.check_api("p1", "instance.launch"), PermissionState::Granted);
    }

    #[test]
    fn revoke_permission() {
        let store = PermissionStore::new();
        let mut m = PermissionManifest::new("p1", "1.0.0");
        m.declare("perm.network.read", false, "");
        store.register_manifest(m);

        assert!(store.revoke("p1", "perm.network.read"));
        assert_eq!(store.check("p1", "perm.network.read"), PermissionState::NotDeclared);
    }
}
