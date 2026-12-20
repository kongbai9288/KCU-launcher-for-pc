//! 权限 Manifest — 插件声明所需权限（对齐 Android `<uses-permission>`）
//!
//! 每个插件在加载时提交 Manifest，声明它需要的所有权限。
//! Manifest 中的权限必须存在于 `PERMISSION_CATALOG` 中。
//!
//! 署名: GLM

use crate::permissions::catalog::{find, PermissionDef, PermissionLevel};
use crate::permissions::{MAX_MANIFEST_ENTRIES, PERMISSION_PREFIX};

/// Manifest 条目 — 单条权限声明
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestEntry {
    /// 权限 ID，如 "perm.network.download"
    pub permission_id: String,
    /// 是否为可选权限（可选权限被拒绝时不阻止加载）
    pub optional: bool,
    /// 声明理由（对齐 Android `android:rationale`）
    pub rationale: String,
}

/// 权限 Manifest — 插件的完整权限声明
#[derive(Debug, Clone)]
pub struct PermissionManifest {
    /// 插件 ID
    pub plugin_id: String,
    /// 插件版本
    pub plugin_version: String,
    /// 声明的权限列表
    pub entries: Vec<ManifestEntry>,
    /// 插件签名指纹（用于 Signature 级权限校验，对齐 ed25519）
    pub signature_fingerprint: Option<String>,
}

/// Manifest 校验结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestResult {
    /// 校验通过
    Ok,
    /// 权限 ID 不存在
    UnknownPermission,
    /// 声明数量超限
    TooManyEntries,
    /// 插件 ID 无效
    InvalidPluginId,
    /// 缺少必要权限（Signature 级不匹配）
    SignatureRequired,
}

impl ManifestResult {
    pub fn code(&self) -> &'static str {
        match self {
            ManifestResult::Ok => "ok",
            ManifestResult::UnknownPermission => "unknown_permission",
            ManifestResult::TooManyEntries => "too_many_entries",
            ManifestResult::InvalidPluginId => "invalid_plugin_id",
            ManifestResult::SignatureRequired => "signature_required",
        }
    }

    pub fn accepted(&self) -> bool {
        *self == ManifestResult::Ok
    }
}

impl PermissionManifest {
    /// 创建空 Manifest
    pub fn new(plugin_id: &str, plugin_version: &str) -> Self {
        Self {
            plugin_id: plugin_id.to_string(),
            plugin_version: plugin_version.to_string(),
            entries: Vec::new(),
            signature_fingerprint: None,
        }
    }

    /// 添加权限声明
    pub fn declare(&mut self, permission_id: &str, optional: bool, rationale: &str) -> ManifestResult {
        if self.entries.len() >= MAX_MANIFEST_ENTRIES {
            return ManifestResult::TooManyEntries;
        }

        if find(permission_id).is_none() {
            return ManifestResult::UnknownPermission;
        }

        if self.entries.iter().any(|e| e.permission_id == permission_id) {
            return ManifestResult::Ok; // 幂等：重复声明不报错
        }

        self.entries.push(ManifestEntry {
            permission_id: permission_id.to_string(),
            optional,
            rationale: rationale.to_string(),
        });

        ManifestResult::Ok
    }

    /// 校验 Manifest 完整性
    pub fn validate(&self) -> ManifestResult {
        if self.plugin_id.is_empty() {
            return ManifestResult::InvalidPluginId;
        }

        if self.entries.len() > MAX_MANIFEST_ENTRIES {
            return ManifestResult::TooManyEntries;
        }

        // 所有权限必须存在于目录中
        for entry in &self.entries {
            if find(&entry.permission_id).is_none() {
                return ManifestResult::UnknownPermission;
            }
        }

        // Signature 级权限需要签名指纹
        for entry in &self.entries {
            if let Some(def) = find(&entry.permission_id) {
                if def.level == PermissionLevel::Signature && self.signature_fingerprint.is_none() {
                    return ManifestResult::SignatureRequired;
                }
            }
        }

        ManifestResult::Ok
    }

    /// 获取必选权限（optional=false）
    pub fn required_permissions(&self) -> Vec<&ManifestEntry> {
        self.entries.iter().filter(|e| !e.optional).collect()
    }

    /// 获取可选权限（optional=true）
    pub fn optional_permissions(&self) -> Vec<&ManifestEntry> {
        self.entries.iter().filter(|e| e.optional).collect()
    }

    /// 获取所有危险权限
    pub fn dangerous_permissions(&self) -> Vec<(&ManifestEntry, &'static PermissionDef)> {
        self.entries
            .iter()
            .filter_map(|e| {
                find(&e.permission_id).and_then(|d| {
                    if d.level == PermissionLevel::Dangerous {
                        Some((e, d))
                    } else {
                        None
                    }
                })
            })
            .collect()
    }

    /// 获取按组分类的权限
    pub fn permissions_by_group(&self) -> std::collections::BTreeMap<String, Vec<&ManifestEntry>> {
        let mut map = std::collections::BTreeMap::new();
        for entry in &self.entries {
            if let Some(def) = find(&entry.permission_id) {
                map.entry(def.group.code().to_string())
                    .or_insert_with(Vec::new)
                    .push(entry);
            }
        }
        map
    }

    /// 是否声明了某个权限
    pub fn declares(&self, permission_id: &str) -> bool {
        self.entries.iter().any(|e| e.permission_id == permission_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_validates_with_known_permissions() {
        let mut m = PermissionManifest::new("helper", "1.0.0");
        assert_eq!(m.declare("perm.network.read", false, "读取下载历史"), ManifestResult::Ok);
        assert_eq!(m.declare("perm.ai.chat", true, "可选AI功能"), ManifestResult::Ok);
        assert_eq!(m.validate(), ManifestResult::Ok);
        assert_eq!(m.entries.len(), 2);
    }

    #[test]
    fn unknown_permission_rejected() {
        let mut m = PermissionManifest::new("helper", "1.0.0");
        assert_eq!(m.declare("perm.nonexistent", false, ""), ManifestResult::UnknownPermission);
    }

    #[test]
    fn signature_permission_requires_fingerprint() {
        let mut m = PermissionManifest::new("helper", "1.0.0");
        assert_eq!(m.declare("perm.plugin.manage", false, ""), ManifestResult::Ok);
        assert_eq!(m.validate(), ManifestResult::SignatureRequired);

        m.signature_fingerprint = Some("abc123".to_string());
        assert_eq!(m.validate(), ManifestResult::Ok);
    }

    #[test]
    fn required_vs_optional() {
        let mut m = PermissionManifest::new("helper", "1.0.0");
        m.declare("perm.network.read", false, "必需");
        m.declare("perm.ai.chat", true, "可选");
        assert_eq!(m.required_permissions().len(), 1);
        assert_eq!(m.optional_permissions().len(), 1);
    }

    #[test]
    fn dangerous_permissions_filtered() {
        let mut m = PermissionManifest::new("helper", "1.0.0");
        m.declare("perm.network.read", false, ""); // Normal
        m.declare("perm.network.download", false, ""); // Dangerous
        m.declare("perm.ai.chat", true, ""); // Dangerous
        assert_eq!(m.dangerous_permissions().len(), 2);
    }

    #[test]
    fn duplicate_declare_is_idempotent() {
        let mut m = PermissionManifest::new("helper", "1.0.0");
        assert_eq!(m.declare("perm.network.read", false, ""), ManifestResult::Ok);
        assert_eq!(m.declare("perm.network.read", false, ""), ManifestResult::Ok);
        assert_eq!(m.entries.len(), 1);
    }
}
