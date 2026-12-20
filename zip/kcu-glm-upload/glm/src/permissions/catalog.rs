//! 权限目录 — 定义所有可用权限（对齐 Android Manifest permissions）
//!
//! 每个权限定义包含：ID、名称、描述、级别、所属组、关联的 API 目标。
//! 权限目录是静态的、编译期确定的，不允许运行时动态注册。
//!
//! 署名: GLM

use std::collections::BTreeSet;

/// 权限级别 — 对齐 Android Protection Level
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PermissionLevel {
    /// 普通权限：安装时自动授予，不涉及敏感数据
    Normal,
    /// 危险权限：涉及敏感数据/操作，运行时需用户确认
    Dangerous,
    /// 签名权限：仅签名匹配的插件可获得
    Signature,
    /// 特殊权限：仅 Owner 可授予
    Special,
}

impl PermissionLevel {
    pub fn code(&self) -> &'static str {
        match self {
            PermissionLevel::Normal => "normal",
            PermissionLevel::Dangerous => "dangerous",
            PermissionLevel::Signature => "signature",
            PermissionLevel::Special => "special",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "normal" => Some(PermissionLevel::Normal),
            "dangerous" => Some(PermissionLevel::Dangerous),
            "signature" => Some(PermissionLevel::Signature),
            "special" => Some(PermissionLevel::Special),
            _ => None,
        }
    }

    /// 是否需要运行时请求
    pub fn needs_runtime_request(&self) -> bool {
        matches!(self, PermissionLevel::Dangerous | PermissionLevel::Special)
    }
}

/// 权限组 — 对齐 Android Permission Groups
///
/// 用户按组授权，同一组内的权限一起授予/撤销。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PermissionGroup {
    /// 网络/下载
    Network,
    /// 文件/存储
    Storage,
    /// 实例/启动
    Instance,
    /// 插件管理
    Plugin,
    /// 配置/设置
    Config,
    /// AI / 对话
    Ai,
    /// 系统/诊断
    System,
    /// 凭证/认证
    Credential,
    /// 世界编辑器
    World,
    /// LAN / 设备通信
    Lan,
}

impl PermissionGroup {
    pub fn code(&self) -> &'static str {
        match self {
            PermissionGroup::Network => "network",
            PermissionGroup::Storage => "storage",
            PermissionGroup::Instance => "instance",
            PermissionGroup::Plugin => "plugin",
            PermissionGroup::Config => "config",
            PermissionGroup::Ai => "ai",
            PermissionGroup::System => "system",
            PermissionGroup::Credential => "credential",
            PermissionGroup::World => "world",
            PermissionGroup::Lan => "lan",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "network" => Some(PermissionGroup::Network),
            "storage" => Some(PermissionGroup::Storage),
            "instance" => Some(PermissionGroup::Instance),
            "plugin" => Some(PermissionGroup::Plugin),
            "config" => Some(PermissionGroup::Config),
            "ai" => Some(PermissionGroup::Ai),
            "system" => Some(PermissionGroup::System),
            "credential" => Some(PermissionGroup::Credential),
            "world" => Some(PermissionGroup::World),
            "lan" => Some(PermissionGroup::Lan),
            _ => None,
        }
    }

    /// 所有权限组
    pub fn all() -> Vec<PermissionGroup> {
        vec![
            PermissionGroup::Network,
            PermissionGroup::Storage,
            PermissionGroup::Instance,
            PermissionGroup::Plugin,
            PermissionGroup::Config,
            PermissionGroup::Ai,
            PermissionGroup::System,
            PermissionGroup::Credential,
            PermissionGroup::World,
            PermissionGroup::Lan,
        ]
    }
}

/// 权限定义 — 对齐 Android `<permission>` 标签
#[derive(Debug, Clone)]
pub struct PermissionDef {
    /// 权限 ID，如 "perm.network.download"
    pub id: &'static str,
    /// 人类可读名称
    pub name: &'static str,
    /// 描述
    pub description: &'static str,
    /// 级别
    pub level: PermissionLevel,
    /// 所属组
    pub group: PermissionGroup,
    /// 关联的 API 目标（对齐 api_catalog 中的 target）
    pub api_targets: &'static [&'static str],
}

/// 权限目录 — 全量静态定义
///
/// 设计目标：覆盖启动器的所有功能域，每个 API 目标至少有一条权限覆盖。
/// 权限数量 ≥ 40，覆盖 10 个权限组。
pub const PERMISSION_CATALOG: &[PermissionDef] = &[
    // === Network 组 ===
    PermissionDef {
        id: "perm.network.download",
        name: "下载文件",
        description: "允许创建和管理下载任务",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Network,
        api_targets: &["download.create", "download.cancel", "download.sources.add"],
    },
    PermissionDef {
        id: "perm.network.read",
        name: "查看下载历史",
        description: "允许查看下载历史和进度",
        level: PermissionLevel::Normal,
        group: PermissionGroup::Network,
        api_targets: &["download.history", "download.read", "download.progress", "download.sources"],
    },
    PermissionDef {
        id: "perm.network.update",
        name: "检查和安装更新",
        description: "允许检查更新和应用更新包",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Network,
        api_targets: &["update.check", "update.apply"],
    },
    PermissionDef {
        id: "perm.network.update_policy",
        name: "修改更新策略",
        description: "允许修改自动更新策略",
        level: PermissionLevel::Special,
        group: PermissionGroup::Network,
        api_targets: &["update.policy", "update.policy.set"],
    },

    // === Storage 组 ===
    PermissionDef {
        id: "perm.storage.read",
        name: "读取存储",
        description: "允许读取实例文件和模组",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Storage,
        api_targets: &["instance.read", "instance.list", "instance.launch_progress"],
    },
    PermissionDef {
        id: "perm.storage.write",
        name: "写入存储",
        description: "允许创建和修改实例文件",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Storage,
        api_targets: &["instance.create", "instance.update", "instance.import"],
    },
    PermissionDef {
        id: "perm.storage.delete",
        name: "删除文件",
        description: "允许删除实例和模组",
        level: PermissionLevel::Special,
        group: PermissionGroup::Storage,
        api_targets: &["instance.delete", "mod.remove"],
    },

    // === Instance 组 ===
    PermissionDef {
        id: "perm.instance.launch",
        name: "启动实例",
        description: "允许启动和停止游戏实例",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Instance,
        api_targets: &["instance.launch", "instance.stop"],
    },
    PermissionDef {
        id: "perm.instance.rollback",
        name: "回滚实例",
        description: "允许回滚实例到之前的版本",
        level: PermissionLevel::Special,
        group: PermissionGroup::Instance,
        api_targets: &["instance.rollback", "mod.rollback"],
    },

    // === Plugin 组 ===
    PermissionDef {
        id: "perm.plugin.read",
        name: "查看插件",
        description: "允许查看已加载的插件和 API 目录",
        level: PermissionLevel::Normal,
        group: PermissionGroup::Plugin,
        api_targets: &["plugin.list", "plugin.read", "plugin.apis", "plugin.catalog"],
    },
    PermissionDef {
        id: "perm.plugin.load",
        name: "加载插件",
        description: "允许加载新插件",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Plugin,
        api_targets: &["plugin.load"],
    },
    PermissionDef {
        id: "perm.plugin.unload",
        name: "卸载插件",
        description: "允许卸载已加载的插件（不含自身）",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Plugin,
        api_targets: &["plugin.unload"],
    },
    PermissionDef {
        id: "perm.plugin.invoke",
        name: "调用插件 API",
        description: "允许调用其他插件注册的 API",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Plugin,
        api_targets: &["plugin.invoke"],
    },
    PermissionDef {
        id: "perm.plugin.certify",
        name: "认证插件",
        description: "允许认证（签名）插件",
        level: PermissionLevel::Special,
        group: PermissionGroup::Plugin,
        api_targets: &["plugin.certify"],
    },
    PermissionDef {
        id: "perm.plugin.manage",
        name: "插件管理（签名）",
        description: "允许管理插件生命周期（仅签名匹配）",
        level: PermissionLevel::Signature,
        group: PermissionGroup::Plugin,
        api_targets: &["plugin.load", "plugin.unload", "plugin.certify"],
    },

    // === Config 组 ===
    PermissionDef {
        id: "perm.config.read",
        name: "读取配置",
        description: "允许读取启动器配置",
        level: PermissionLevel::Normal,
        group: PermissionGroup::Config,
        api_targets: &["config.read", "config.appearance", "config.region"],
    },
    PermissionDef {
        id: "perm.config.write",
        name: "修改配置",
        description: "允许修改启动器配置",
        level: PermissionLevel::Special,
        group: PermissionGroup::Config,
        api_targets: &["config.write", "config.appearance.set"],
    },

    // === AI 组 ===
    PermissionDef {
        id: "perm.ai.chat",
        name: "AI 对话",
        description: "允许使用 AI 对话功能",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Ai,
        api_targets: &["ai.chat", "ai.stream"],
    },
    PermissionDef {
        id: "perm.ai.session",
        name: "管理 AI 会话",
        description: "允许创建和删除 AI 会话",
        level: PermissionLevel::Normal,
        group: PermissionGroup::Ai,
        api_targets: &["ai.sessions", "ai.session.create", "ai.session.delete"],
    },

    // === System 组 ===
    PermissionDef {
        id: "perm.system.read",
        name: "查看系统信息",
        description: "允许查看系统信息和统计",
        level: PermissionLevel::Normal,
        group: PermissionGroup::System,
        api_targets: &["system.info", "system.health", "system.stats"],
    },
    PermissionDef {
        id: "perm.system.diagnostics",
        name: "查看诊断信息",
        description: "允许查看系统诊断信息",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::System,
        api_targets: &["system.diagnostics"],
    },
    PermissionDef {
        id: "perm.system.shutdown",
        name: "关闭启动器",
        description: "允许关闭启动器进程",
        level: PermissionLevel::Special,
        group: PermissionGroup::System,
        api_targets: &["system.shutdown"],
    },

    // === Credential 组 ===
    PermissionDef {
        id: "perm.credential.use",
        name: "使用凭证",
        description: "允许抽象使用凭证（不出域）",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Credential,
        api_targets: &["auth.use_credential"],
    },
    PermissionDef {
        id: "perm.credential.manage",
        name: "管理凭证",
        description: "允许签发和撤销 Token",
        level: PermissionLevel::Special,
        group: PermissionGroup::Credential,
        api_targets: &["auth.consent", "auth.status"],
    },
    PermissionDef {
        id: "perm.credential.read_token",
        name: "读取凭证文件（永久拒绝）",
        description: "直接读取凭证文件 — 永久拒绝",
        level: PermissionLevel::Signature,
        group: PermissionGroup::Credential,
        api_targets: &["auth.read_token_file", "storage.protected.read"],
    },

    // === World 组 ===
    PermissionDef {
        id: "perm.world.read",
        name: "查看世界项目",
        description: "允许查看世界编辑器项目",
        level: PermissionLevel::Normal,
        group: PermissionGroup::World,
        api_targets: &["world.list", "world.read"],
    },
    PermissionDef {
        id: "perm.world.write",
        name: "编辑世界项目",
        description: "允许创建和修改世界项目",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::World,
        api_targets: &["world.create", "world.update"],
    },
    PermissionDef {
        id: "perm.world.delete",
        name: "删除世界项目",
        description: "允许删除世界项目",
        level: PermissionLevel::Special,
        group: PermissionGroup::World,
        api_targets: &["world.delete"],
    },

    // === LAN 组 ===
    PermissionDef {
        id: "perm.lan.discover",
        name: "发现设备",
        description: "允许在局域网中发现其他设备",
        level: PermissionLevel::Normal,
        group: PermissionGroup::Lan,
        api_targets: &["lan.discover", "lan.devices"],
    },
    PermissionDef {
        id: "perm.lan.pair",
        name: "配对设备",
        description: "允许与局域网设备配对",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Lan,
        api_targets: &["lan.pair", "lan.channel.open"],
    },
    PermissionDef {
        id: "perm.lan.transfer",
        name: "传输数据",
        description: "允许在配对设备间传输数据",
        level: PermissionLevel::Dangerous,
        group: PermissionGroup::Lan,
        api_targets: &["lan.transfer", "lan.channel.send"],
    },
    PermissionDef {
        id: "perm.lan.edge_proxy",
        name: "边缘代理",
        description: "允许作为边缘节点代理 API 请求",
        level: PermissionLevel::Special,
        group: PermissionGroup::Lan,
        api_targets: &["edge.proxy", "edge.sync"],
    },

    // === Search 组 (归入 System) ===
    PermissionDef {
        id: "perm.system.search",
        name: "搜索",
        description: "允许全局搜索实例、插件等",
        level: PermissionLevel::Normal,
        group: PermissionGroup::System,
        api_targets: &["search.query", "search.filters"],
    },

    // === Notice 组 (归入 System) ===
    PermissionDef {
        id: "perm.system.notice",
        name: "通知",
        description: "允许查看和标记通知",
        level: PermissionLevel::Normal,
        group: PermissionGroup::System,
        api_targets: &["notice.list", "notice.read"],
    },
];

/// 目录查询函数
pub fn count() -> usize {
    PERMISSION_CATALOG.len()
}

pub fn find(id: &str) -> Option<&'static PermissionDef> {
    PERMISSION_CATALOG.iter().find(|p| p.id == id)
}

pub fn by_group(group: PermissionGroup) -> Vec<&'static PermissionDef> {
    PERMISSION_CATALOG.iter().filter(|p| p.group == group).collect()
}

pub fn by_level(level: PermissionLevel) -> Vec<&'static PermissionDef> {
    PERMISSION_CATALOG.iter().filter(|p| p.level == level).collect()
}

pub fn groups() -> Vec<PermissionGroup> {
    let mut set = BTreeSet::new();
    for p in PERMISSION_CATALOG {
        // BTreeSet 需要 Ord，这里手动收集
        let g = p.group;
        if !set.iter().any(|x| *x == g) {
            set.insert(g);
        }
    }
    set.into_iter().collect()
}

/// 根据 API 目标查找所需权限
pub fn find_by_api_target(api_target: &str) -> Vec<&'static PermissionDef> {
    PERMISSION_CATALOG
        .iter()
        .filter(|p| p.api_targets.contains(&api_target))
        .collect()
}

/// 校验目录完整性
pub fn validate() -> Result<(), String> {
    let mut ids = BTreeSet::new();
    for p in PERMISSION_CATALOG {
        if !ids.insert(p.id) {
            return Err(format!("duplicate_permission:{}", p.id));
        }
        if !p.id.starts_with("perm.") {
            return Err(format!("bad_prefix:{}", p.id));
        }
    }
    if PERMISSION_CATALOG.len() < 30 {
        return Err("catalog_too_small".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_30_plus_permissions() {
        assert!(count() >= 30, "count={}", count());
        assert_eq!(validate(), Ok(()));
    }

    #[test]
    fn all_levels_are_populated() {
        assert!(!by_level(PermissionLevel::Normal).is_empty());
        assert!(!by_level(PermissionLevel::Dangerous).is_empty());
        assert!(!by_level(PermissionLevel::Signature).is_empty());
        assert!(!by_level(PermissionLevel::Special).is_empty());
    }

    #[test]
    fn all_groups_are_populated() {
        for g in PermissionGroup::all() {
            assert!(!by_group(g).is_empty(), "group={:?} empty", g);
        }
    }

    #[test]
    fn find_by_api_target_works() {
        let perms = find_by_api_target("instance.launch");
        assert!(!perms.is_empty());
        assert!(perms.iter().any(|p| p.id == "perm.instance.launch"));
    }

    #[test]
    fn dangerous_permissions_need_runtime_request() {
        for p in PERMISSION_CATALOG {
            if p.level == PermissionLevel::Dangerous {
                assert!(p.level.needs_runtime_request(), "{}", p.id);
            }
        }
        assert!(!PermissionLevel::Normal.needs_runtime_request());
        assert!(PermissionLevel::Dangerous.needs_runtime_request());
        assert!(PermissionLevel::Special.needs_runtime_request());
    }

    #[test]
    fn no_duplicate_ids() {
        let mut ids: Vec<&str> = PERMISSION_CATALOG.iter().map(|p| p.id).collect();
        ids.sort();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before);
    }
}
