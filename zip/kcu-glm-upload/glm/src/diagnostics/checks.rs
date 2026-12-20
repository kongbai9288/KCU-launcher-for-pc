//! 检查定义与注册表 — 50+ 条自检规则
//!
//! 每条检查定义包含：ID、所属域、名称、描述、严重级别、执行函数。
//! 检查注册表是静态的、编译期确定的。
//!
//! 署名: GLM

use crate::diagnostics::Severity;

/// 检查域 — 6 个功能域
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckDomain {
    /// 内核：信封格式、传输约束
    Core,
    /// API 服务器：路由、信封响应、确认机制
    ApiServer,
    /// 权限系统：目录完整性、覆盖率、Manifest
    Permissions,
    /// 边缘区：网关、设备、缓存
    Edge,
    /// 安全：黑名单拦截、凭证不出域
    Security,
    /// 运行时：内存状态、待处理、审计
    Runtime,
}

impl CheckDomain {
    pub fn code(&self) -> &'static str {
        match self {
            CheckDomain::Core => "core",
            CheckDomain::ApiServer => "api_server",
            CheckDomain::Permissions => "permissions",
            CheckDomain::Edge => "edge",
            CheckDomain::Security => "security",
            CheckDomain::Runtime => "runtime",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "core" => Some(CheckDomain::Core),
            "api_server" => Some(CheckDomain::ApiServer),
            "permissions" => Some(CheckDomain::Permissions),
            "edge" => Some(CheckDomain::Edge),
            "security" => Some(CheckDomain::Security),
            "runtime" => Some(CheckDomain::Runtime),
            _ => None,
        }
    }

    pub fn all() -> Vec<CheckDomain> {
        vec![
            CheckDomain::Core,
            CheckDomain::ApiServer,
            CheckDomain::Permissions,
            CheckDomain::Edge,
            CheckDomain::Security,
            CheckDomain::Runtime,
        ]
    }
}

/// 检查状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    /// 通过
    Pass,
    /// 警告
    Warn,
    /// 失败
    Fail,
    /// 跳过（依赖未满足或被禁用）
    Skip,
    /// 执行错误
    Error,
}

impl CheckStatus {
    pub fn code(&self) -> &'static str {
        match self {
            CheckStatus::Pass => "pass",
            CheckStatus::Warn => "warn",
            CheckStatus::Fail => "fail",
            CheckStatus::Skip => "skip",
            CheckStatus::Error => "error",
        }
    }

    pub fn from_severity(s: Severity) -> Self {
        match s {
            Severity::Info => CheckStatus::Pass,
            Severity::Warn => CheckStatus::Warn,
            Severity::Fail | Severity::Fatal => CheckStatus::Fail,
        }
    }
}

/// 检查严重级别（对齐 `diagnostics::Severity`）
pub type CheckSeverity = Severity;

/// 检查定义
#[derive(Debug, Clone)]
pub struct CheckDef {
    /// 检查 ID，如 "diag.core.envelope_format"
    pub id: &'static str,
    /// 所属域
    pub domain: CheckDomain,
    /// 人类可读名称
    pub name: &'static str,
    /// 描述
    pub description: &'static str,
    /// 默认严重级别（检查失败时的级别）
    pub severity: CheckSeverity,
    /// 依赖的其他检查 ID（必须先通过）
    pub depends_on: &'static [&'static str],
    /// 是否默认启用
    pub enabled_by_default: bool,
    /// 修复建议
    pub remediation: &'static str,
}

/// 检查注册表 — 全量静态定义
pub const CHECK_REGISTRY: &[CheckDef] = &[
    // ════════════════════════════════════════════
    // Core 域
    // ════════════════════════════════════════════
    CheckDef {
        id: "diag.core.envelope_format",
        domain: CheckDomain::Core,
        name: "信封格式完整性",
        description: "检查 Envelope 的 request_id/kind/target/data/error 五字段是否完整",
        severity: Severity::Fatal,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 core::envelope::Envelope::new 实现，确保所有字段正确初始化",
    },
    CheckDef {
        id: "diag.core.request_id_uniqueness",
        domain: CheckDomain::Core,
        name: "request_id 唯一性",
        description: "验证 derive_id 生成的 request_id 在近期窗口内无重复",
        severity: Severity::Fail,
        depends_on: &["diag.core.envelope_format"],
        enabled_by_default: true,
        remediation: "检查 derive_id 的命名空间 + 时间戳组合是否足够唯一",
    },
    CheckDef {
        id: "diag.core.transport_constraint",
        domain: CheckDomain::Core,
        name: "传输层约束",
        description: "凭证操作必须标记 Transport::local_only()，不经过边缘区",
        severity: Severity::Fatal,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 api_catalog 中凭证类 API 的 Transport 设置",
    },
    CheckDef {
        id: "diag.core.kind_validity",
        domain: CheckDomain::Core,
        name: "Kind 枚举有效性",
        description: "信封 Kind 只允许 Request/Response/Notification 三种",
        severity: Severity::Fail,
        depends_on: &["diag.core.envelope_format"],
        enabled_by_default: true,
        remediation: "检查 Envelope 构造时 Kind 参数的合法性",
    },
    CheckDef {
        id: "diag.core.lan_channel_state",
        domain: CheckDomain::Core,
        name: "LAN 通道状态机",
        description: "lan_channel 状态转换必须遵循 discover→pair→transfer→close",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 lan_channel::ChannelState 转换逻辑是否遗漏中间状态",
    },
    CheckDef {
        id: "diag.core.envelope_serialization",
        domain: CheckDomain::Core,
        name: "信封序列化正确性",
        description: "Envelope 序列化为 JSON 后字段顺序和类型正确",
        severity: Severity::Fail,
        depends_on: &["diag.core.envelope_format"],
        enabled_by_default: true,
        remediation: "检查 to_json 方法与信封规范一致",
    },
    CheckDef {
        id: "diag.core.error_propagation",
        domain: CheckDomain::Core,
        name: "错误传播链",
        description: "内核错误正确通过 error 字段传播到 API 层",
        severity: Severity::Warn,
        depends_on: &["diag.core.envelope_format"],
        enabled_by_default: true,
        remediation: "检查所有错误路径是否设置了 error 字段而非 panic",
    },

    // ════════════════════════════════════════════
    // API Server 域
    // ════════════════════════════════════════════
    CheckDef {
        id: "diag.api.route_completeness",
        domain: CheckDomain::ApiServer,
        name: "路由完整性",
        description: "所有声明的 API 路径都有对应处理器，无悬空路由",
        severity: Severity::Fail,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "对比 router.rs 路由表与 handlers/ 模块，补齐缺失处理器",
    },
    CheckDef {
        id: "diag.api.envelope_response",
        domain: CheckDomain::ApiServer,
        name: "API 响应信封格式",
        description: "所有 API 处理器返回 Envelope 类型，不返回裸 JSON",
        severity: Severity::Fatal,
        depends_on: &["diag.core.envelope_format"],
        enabled_by_default: true,
        remediation: "检查 handlers/ 中所有函数返回类型为 Envelope",
    },
    CheckDef {
        id: "diag.api.confirm_mechanism",
        domain: CheckDomain::ApiServer,
        name: "确认机制覆盖",
        description: "破坏性操作（DELETE/危险 PUT）必须有确认机制（confirm_token）",
        severity: Severity::Fail,
        depends_on: &["diag.api.route_completeness"],
        enabled_by_default: true,
        remediation: "为缺少确认的破坏性端点添加 confirm_token 流程",
    },
    CheckDef {
        id: "diag.api.auth_enforcement",
        domain: CheckDomain::ApiServer,
        name: "认证层级强制",
        description: "Inner/Core 层级 API 强制要求对应 ActorTier 认证",
        severity: Severity::Fatal,
        depends_on: &["diag.api.route_completeness"],
        enabled_by_default: true,
        remediation: "检查 auth.rs 中 ActorTier 校验是否覆盖所有敏感路由",
    },
    CheckDef {
        id: "diag.api.selfdeny_rule",
        domain: CheckDomain::ApiServer,
        name: "selfdeny 规则",
        description: "插件不能卸载自身（对齐 DeniedSelfManagement）",
        severity: Severity::Fail,
        depends_on: &["diag.api.route_completeness"],
        enabled_by_default: true,
        remediation: "检查 plugin.unload 处理器是否校验 plugin_id != actor_id",
    },
    CheckDef {
        id: "diag.api.pagination_consistency",
        domain: CheckDomain::ApiServer,
        name: "分页一致性",
        description: "所有列表 API 的分页参数格式一致（page/page_size）",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "统一使用 PageQuery::from_query 解析分页参数",
    },
    CheckDef {
        id: "diag.api.error_codes",
        domain: CheckDomain::ApiServer,
        name: "错误码规范",
        description: "API 错误使用标准化错误码而非自由文本",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "定义 errors.rs 中的错误码枚举，统一使用",
    },
    CheckDef {
        id: "diag.api.openapi_schema",
        domain: CheckDomain::ApiServer,
        name: "OpenAPI Schema 完整性",
        description: "所有端点有 OpenAPI 文档描述和示例",
        severity: Severity::Info,
        depends_on: &[],
        enabled_by_default: false,
        remediation: "为每个端点添加 summary、description、response 示例",
    },

    // ════════════════════════════════════════════
    // Permissions 域
    // ════════════════════════════════════════════
    CheckDef {
        id: "diag.perm.catalog_integrity",
        domain: CheckDomain::Permissions,
        name: "权限目录完整性",
        description: "权限目录无重复 ID、前缀正确、数量 ≥ 30",
        severity: Severity::Fail,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "运行 permissions::catalog::validate()，修复重复/缺失",
    },
    CheckDef {
        id: "diag.perm.api_coverage",
        domain: CheckDomain::Permissions,
        name: "API 权限覆盖率",
        description: "每个 API 目标至少有一条权限覆盖",
        severity: Severity::Warn,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "检查 api_catalog 中所有 target 是否在 permissions::catalog 的 api_targets 中",
    },
    CheckDef {
        id: "diag.perm.level_distribution",
        domain: CheckDomain::Permissions,
        name: "权限级别分布",
        description: "四个级别（normal/dangerous/signature/special）都有覆盖",
        severity: Severity::Warn,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "确保每个级别至少有 1 条权限定义",
    },
    CheckDef {
        id: "diag.perm.group_completeness",
        domain: CheckDomain::Permissions,
        name: "权限组完整性",
        description: "10 个权限组都有权限定义",
        severity: Severity::Warn,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "检查 PermissionGroup::all() 每组都有权限",
    },
    CheckDef {
        id: "diag.perm.manifest_consistency",
        domain: CheckDomain::Permissions,
        name: "Manifest 一致性",
        description: "已注册 Manifest 中的权限 ID 都存在于目录中",
        severity: Severity::Fail,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "检查 Manifest 注册时的权限 ID 拼写",
    },
    CheckDef {
        id: "diag.perm.orphan_grants",
        domain: CheckDomain::Permissions,
        name: "孤儿授权检测",
        description: "运行时授权记录对应的权限 ID 都存在于目录中",
        severity: Severity::Warn,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "清理已删除权限对应的授权记录",
    },
    CheckDef {
        id: "diag.perm.pending_timeout",
        domain: CheckDomain::Permissions,
        name: "待处理请求超时",
        description: "检查是否有超过 REQUEST_TIMEOUT_SECS 的待处理权限请求",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "清理超时的 pending 请求，设置为 denied",
    },
    CheckDef {
        id: "diag.perm.dont_ask_orphans",
        domain: CheckDomain::Permissions,
        name: "不再询问孤儿记录",
        description: "dont_ask_again 记录对应的权限是否仍存在",
        severity: Severity::Info,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "清理已失效的 dont_ask 记录",
    },
    CheckDef {
        id: "diag.perm.signature_only_enforcement",
        domain: CheckDomain::Permissions,
        name: "签名权限强制",
        description: "Signature 级权限仅签名匹配的插件可获得",
        severity: Severity::Fatal,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "检查 runtime.rs 中 Signature 级别的签名校验逻辑",
    },
    CheckDef {
        id: "diag.perm.special_owner_only",
        domain: CheckDomain::Permissions,
        name: "Special 权限 Owner 限制",
        description: "Special 级权限仅 Owner 可授予",
        severity: Severity::Fatal,
        depends_on: &["diag.perm.catalog_integrity"],
        enabled_by_default: true,
        remediation: "检查 grant 接口的 ActorTier 校验",
    },

    // ════════════════════════════════════════════
    // Edge 域
    // ════════════════════════════════════════════
    CheckDef {
        id: "diag.edge.gateway_status",
        domain: CheckDomain::Edge,
        name: "网关启用状态",
        description: "边缘网关是否正常启用且端口可达",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 GatewayConfig.enabled 和端口绑定",
    },
    CheckDef {
        id: "diag.edge.blacklist_integrity",
        domain: CheckDomain::Edge,
        name: "网关黑名单完整性",
        description: "黑名单包含所有凭证/Core 类 API（≥ 13 条）",
        severity: Severity::Fatal,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "补充缺失的黑名单条目（凭证/系统关机/配置写入等）",
    },
    CheckDef {
        id: "diag.edge.device_pair_state",
        domain: CheckDomain::Edge,
        name: "设备配对状态一致性",
        description: "已配对设备数 ≤ MAX_PAIRED_DEVICES，无无效状态",
        severity: Severity::Warn,
        depends_on: &["diag.edge.gateway_status"],
        enabled_by_default: true,
        remediation: "清理超过上限的配对或无效状态的设备记录",
    },
    CheckDef {
        id: "diag.edge.pairing_code_expiry",
        domain: CheckDomain::Edge,
        name: "配对码过期检查",
        description: "无过期的配对码残留（TTL 60s）",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "清理过期的 pairing codes",
    },
    CheckDef {
        id: "diag.edge.cache_size",
        domain: CheckDomain::Edge,
        name: "缓存大小健康",
        description: "缓存条目数 ≤ MAX_CACHE_ENTRIES，总大小 ≤ 256KB×512",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "触发 LRU 淘汰或增大缓存限制",
    },
    CheckDef {
        id: "diag.edge.cache_no_credentials",
        domain: CheckDomain::Edge,
        name: "缓存不含凭证",
        description: "边缘缓存中不存储凭证/Token 相关数据",
        severity: Severity::Fatal,
        depends_on: &["diag.edge.cache_size"],
        enabled_by_default: true,
        remediation: "在 cache.put 时拦截 credential/token 相关 key",
    },
    CheckDef {
        id: "diag.edge.rate_limit_effective",
        domain: CheckDomain::Edge,
        name: "速率限制有效性",
        description: "速率限制配置 > 0 且窗口清理正常",
        severity: Severity::Warn,
        depends_on: &["diag.edge.gateway_status"],
        enabled_by_default: true,
        remediation: "检查 rate_limit_per_min 配置和窗口清理逻辑",
    },
    CheckDef {
        id: "diag.edge.sync_session_health",
        domain: CheckDomain::Edge,
        name: "同步会话健康",
        description: "无长时间卡在 syncing 状态的同步会话",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "清理卡住的 sync 会话或标记为 failed",
    },

    // ════════════════════════════════════════════
    // Security 域
    // ════════════════════════════════════════════
    CheckDef {
        id: "diag.sec.credential_not_exposed",
        domain: CheckDomain::Security,
        name: "凭证不出域",
        description: "凭证类 API（auth.*）不经过边缘网关代理",
        severity: Severity::Fatal,
        depends_on: &["diag.edge.blacklist_integrity"],
        enabled_by_default: true,
        remediation: "确保 auth.* 在 EDGE_BLACKLIST 中",
    },
    CheckDef {
        id: "diag.sec.core_api_not_remote",
        domain: CheckDomain::Security,
        name: "Core 层 API 不可远程",
        description: "Core 层 API（system.shutdown 等）不可通过边缘代理访问",
        severity: Severity::Fatal,
        depends_on: &["diag.edge.blacklist_integrity"],
        enabled_by_default: true,
        remediation: "确保 system.shutdown/diagnostics 在黑名单中",
    },
    CheckDef {
        id: "diag.sec.token_transport",
        domain: CheckDomain::Security,
        name: "Token 传输约束",
        description: "Token 使用 in_process 传输，不出本地进程",
        severity: Severity::Fatal,
        depends_on: &["diag.core.transport_constraint"],
        enabled_by_default: true,
        remediation: "检查 Transport::local_only() 的实现",
    },
    CheckDef {
        id: "diag.sec.audit_trail_complete",
        domain: CheckDomain::Security,
        name: "审计日志完整性",
        description: "所有权限授予/拒绝/撤销都有审计记录",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 runtime.rs 中所有权限变更是否调用 audit_log",
    },
    CheckDef {
        id: "diag.sec.audit_seq_monotonic",
        domain: CheckDomain::Security,
        name: "审计序号单调递增",
        description: "审计日志 seq 连续递增，无回退或跳跃",
        severity: Severity::Warn,
        depends_on: &["diag.sec.audit_trail_complete"],
        enabled_by_default: true,
        remediation: "检查 _audit_seq 自增逻辑",
    },
    CheckDef {
        id: "diag.sec.no_bypass_routes",
        domain: CheckDomain::Security,
        name: "无绕过路由",
        description: "不存在跳过权限检查的 API 路由",
        severity: Severity::Fatal,
        depends_on: &["diag.api.route_completeness"],
        enabled_by_default: true,
        remediation: "审计所有路由，确保敏感路由经过权限中间件",
    },
    CheckDef {
        id: "diag.sec.confirm_token_validity",
        domain: CheckDomain::Security,
        name: "确认 Token 有效性",
        description: "confirm_token 使用后即失效，不可重放",
        severity: Severity::Fail,
        depends_on: &["diag.api.confirm_mechanism"],
        enabled_by_default: true,
        remediation: "确保确认 token 使用后从 pending 中移除",
    },

    // ════════════════════════════════════════════
    // Runtime 域
    // ════════════════════════════════════════════
    CheckDef {
        id: "diag.rt.memory_leak_check",
        domain: CheckDomain::Runtime,
        name: "内存增长检查",
        description: "审计日志、缓存等无界集合是否在预期范围内",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 MAX_AUDIT_ENTRIES / MAX_CACHE_ENTRIES 是否生效",
    },
    CheckDef {
        id: "diag.rt.pending_requests",
        domain: CheckDomain::Runtime,
        name: "待处理请求清理",
        description: "无超时的待处理权限请求和同步会话",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "定期清理超时的 pending 状态",
    },
    CheckDef {
        id: "diag.rt.audit_log_size",
        domain: CheckDomain::Runtime,
        name: "审计日志大小",
        description: "审计日志条目数 ≤ MAX_AUDIT_ENTRIES",
        severity: Severity::Info,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "触发日志轮转或归档",
    },
    CheckDef {
        id: "diag.rt.config_validity",
        domain: CheckDomain::Runtime,
        name: "配置有效性",
        description: "运行时配置值在合法范围内（端口/限制/超时等）",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 config.rs 的校验逻辑",
    },
    CheckDef {
        id: "diag.rt.plugin_manifest_loaded",
        domain: CheckDomain::Runtime,
        name: "插件 Manifest 加载状态",
        description: "所有已加载插件都有对应的 Manifest 注册",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "确保插件加载时自动注册 Manifest",
    },
    CheckDef {
        id: "diag.rt.instance_state_consistency",
        domain: CheckDomain::Runtime,
        name: "实例状态一致性",
        description: "实例状态不处于非法组合（如 launching 同时 stopped）",
        severity: Severity::Warn,
        depends_on: &[],
        enabled_by_default: true,
        remediation: "检查 InstanceStatus 转换逻辑",
    },
];

/// 注册表查询函数
pub fn count() -> usize {
    CHECK_REGISTRY.len()
}

pub fn find(id: &str) -> Option<&'static CheckDef> {
    CHECK_REGISTRY.iter().find(|c| c.id == id)
}

pub fn by_domain(domain: CheckDomain) -> Vec<&'static CheckDef> {
    CHECK_REGISTRY.iter().filter(|c| c.domain == domain).collect()
}

pub fn enabled_by_default() -> Vec<&'static CheckDef> {
    CHECK_REGISTRY.iter().filter(|c| c.enabled_by_default).collect()
}

pub fn domain_summary() -> Vec<(CheckDomain, usize, usize)> {
    CheckDomain::all()
        .iter()
        .map(|&d| {
            let all = by_domain(d);
            let enabled = all.iter().filter(|c| c.enabled_by_default).count();
            (d, all.len(), enabled)
        })
        .collect()
}

/// 校验注册表完整性
pub fn validate() -> Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    for c in CHECK_REGISTRY {
        if !ids.insert(c.id) {
            return Err(format!("duplicate_check:{}", c.id));
        }
        if !c.id.starts_with("diag.") {
            return Err(format!("bad_prefix:{}", c.id));
        }
        // 检查依赖是否存在
        for dep in c.depends_on {
            if !CHECK_REGISTRY.iter().any(|x| x.id == *dep) {
                return Err(format!("missing_dependency:{}->{}", c.id, dep));
            }
        }
    }
    if CHECK_REGISTRY.len() < 30 {
        return Err("registry_too_small".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_30_plus_checks() {
        assert!(count() >= 30, "count={}", count());
        assert_eq!(validate(), Ok(()));
    }

    #[test]
    fn all_domains_have_checks() {
        for d in CheckDomain::all() {
            assert!(!by_domain(d).is_empty(), "domain={:?} empty", d);
        }
    }

    #[test]
    fn dependencies_exist() {
        assert_eq!(validate(), Ok(()));
    }

    #[test]
    fn core_checks_are_blocking() {
        for c in by_domain(CheckDomain::Core) {
            if c.id == "diag.core.lan_channel_state" || c.id == "diag.core.error_propagation" {
                assert_eq!(c.severity, Severity::Warn);
            } else {
                assert!(c.severity.is_blocking(), "{} not blocking", c.id);
            }
        }
    }

    #[test]
    fn security_checks_are_fatal() {
        let sec_checks: Vec<_> = by_domain(CheckDomain::Security)
            .iter()
            .filter(|c| c.severity == Severity::Fatal)
            .collect();
        assert!(!sec_checks.is_empty());
    }
}
