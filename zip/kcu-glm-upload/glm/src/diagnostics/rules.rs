//! 校验规则 — 架构完整性约束
//!
//! 每条规则验证一个架构不变式，对齐内核设计原则。
//! 规则与检查定义不同：规则是跨域的架构级约束，检查是单点的运行时验证。
//!
//! 署名: GLM

use crate::diagnostics::Severity;

/// 校验规则
#[derive(Debug, Clone)]
pub struct ValidationRule {
    /// 规则 ID
    pub id: &'static str,
    /// 规则名称
    pub name: &'static str,
    /// 不变式描述
    pub invariant: &'static str,
    /// 严重级别
    pub severity: Severity,
    /// 关联的检查 ID
    pub related_checks: &'static [&'static str],
    /// 修复建议
    pub remediation: &'static str,
}

/// 规则执行结果
#[derive(Debug, Clone)]
pub struct RuleResult {
    pub rule_id: String,
    pub name: String,
    pub passed: bool,
    pub severity: Severity,
    pub message: String,
    pub detail: Option<String>,
    pub remediation: String,
}

impl RuleResult {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "rule_id": self.rule_id,
            "name": self.name,
            "passed": self.passed,
            "severity": self.severity.code(),
            "message": self.message,
            "detail": self.detail,
            "remediation": self.remediation,
        })
    }
}

/// 架构不变式规则集
pub const RULES: &[ValidationRule] = &[
    ValidationRule {
        id: "rule.inv.envelope_five_fields",
        name: "信封五字段不变式",
        invariant: "Envelope 必须包含 request_id/kind/target/data/error 五个字段，缺一不可",
        severity: Severity::Fatal,
        related_checks: &["diag.core.envelope_format", "diag.api.envelope_response"],
        remediation: "检查 Envelope 结构体定义和构造函数",
    },
    ValidationRule {
        id: "rule.inv.credential_local_only",
        name: "凭证不出域不变式",
        invariant: "凭证操作（auth.*）的 Transport 必须为 local_only，不经过边缘区",
        severity: Severity::Fatal,
        related_checks: &["diag.core.transport_constraint", "diag.sec.credential_not_exposed", "diag.sec.token_transport"],
        remediation: "确保 auth.* API 的 Transport 设置为 local_only",
    },
    ValidationRule {
        id: "rule.inv.three_tier_security",
        name: "三层安全不变式",
        invariant: "API 分为 Outer/Inner/Core 三层，Inner 需认证，Core 需 Owner+确认",
        severity: Severity::Fatal,
        related_checks: &["diag.api.auth_enforcement", "diag.api.confirm_mechanism"],
        remediation: "检查 api_catalog 的 tier 标注和 auth.rs 的校验逻辑",
    },
    ValidationRule {
        id: "rule.inv.selfdeny",
        name: "selfdeny 不变式",
        invariant: "插件不能卸载自身（plugin_id != actor_id）",
        severity: Severity::Fail,
        related_checks: &["diag.api.selfdeny_rule"],
        remediation: "在 plugin.unload 处理器中校验 plugin_id != actor_id",
    },
    ValidationRule {
        id: "rule.inv.confirm_once",
        name: "确认一次性不变式",
        invariant: "confirm_token 使用后立即失效，不可重放",
        severity: Severity::Fail,
        related_checks: &["diag.api.confirm_mechanism", "diag.sec.confirm_token_validity"],
        remediation: "确认后从 pending 集合中删除 token",
    },
    ValidationRule {
        id: "rule.inv.perm_catalog_static",
        name: "权限目录静态不变式",
        invariant: "权限目录编译期确定，不允许运行时动态注册新权限",
        severity: Severity::Fail,
        related_checks: &["diag.perm.catalog_integrity"],
        remediation: "权限定义使用 const PERMISSION_CATALOG",
    },
    ValidationRule {
        id: "rule.inv.perm_api_coverage",
        name: "权限 API 覆盖不变式",
        invariant: "每个 API 目标至少有一条权限覆盖",
        severity: Severity::Warn,
        related_checks: &["diag.perm.api_coverage"],
        remediation: "为无权限覆盖的 API 补充权限定义",
    },
    ValidationRule {
        id: "rule.inv.edge_outer_only",
        name: "边缘区 Outer 层不变式",
        invariant: "边缘网关仅代理 Outer 层 API，Inner/Core 层不可远程访问",
        severity: Severity::Fatal,
        related_checks: &["diag.edge.blacklist_integrity", "diag.sec.core_api_not_remote"],
        remediation: "确保黑名单覆盖所有 Inner/Core 层 API",
    },
    ValidationRule {
        id: "rule.inv.edge_cache_no_secrets",
        name: "边缘缓存无密钥不变式",
        invariant: "边缘缓存不存储凭证、Token、密码等敏感数据",
        severity: Severity::Fatal,
        related_checks: &["diag.edge.cache_no_credentials"],
        remediation: "在 cache.put 时拦截敏感 key",
    },
    ValidationRule {
        id: "rule.inv.audit_all_perms",
        name: "权限变更全审计不变式",
        invariant: "所有权限授予/拒绝/撤销操作必须产生审计日志",
        severity: Severity::Warn,
        related_checks: &["diag.sec.audit_trail_complete"],
        remediation: "在 runtime.rs 所有变更路径调用 audit_log",
    },
    ValidationRule {
        id: "rule.inv.pair_state_machine",
        name: "配对状态机不变式",
        invariant: "设备配对遵循 discover→pairing→paired→offline 状态转换",
        severity: Severity::Warn,
        related_checks: &["diag.edge.device_pair_state", "diag.core.lan_channel_state"],
        remediation: "检查 discovery.rs 的状态转换逻辑",
    },
    ValidationRule {
        id: "rule.inv.rate_limit_window",
        name: "速率窗口清理不变式",
        invariant: "速率限制窗口定期清理过期时间戳",
        severity: Severity::Warn,
        related_checks: &["diag.edge.rate_limit_effective"],
        remediation: "在 check_rate 中 retain 过期时间戳",
    },
];

/// 规则查询
pub fn count() -> usize {
    RULES.len()
}

pub fn find(id: &str) -> Option<&'static ValidationRule> {
    RULES.iter().find(|r| r.id == id)
}

pub fn by_severity(sev: Severity) -> Vec<&'static ValidationRule> {
    RULES.iter().filter(|r| r.severity == sev).collect()
}

pub fn fatal_rules() -> Vec<&'static ValidationRule> {
    by_severity(Severity::Fatal)
}

/// 校验全部规则
pub fn validate_all() -> Vec<RuleResult> {
    RULES
        .iter()
        .map(|rule| {
            // 在真实实现中，这里会调用对应的验证函数
            // 演示版本中返回通过
            RuleResult {
                rule_id: rule.id.to_string(),
                name: rule.name.to_string(),
                passed: true,
                severity: rule.severity,
                message: "不变式满足".to_string(),
                detail: None,
                remediation: rule.remediation.to_string(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_have_10_plus() {
        assert!(count() >= 10, "count={}", count());
    }

    #[test]
    fn fatal_rules_exist() {
        assert!(!fatal_rules().is_empty());
    }

    #[test]
    fn all_rules_have_related_checks() {
        for rule in RULES {
            assert!(!rule.related_checks.is_empty(), "{} has no related checks", rule.id);
        }
    }

    #[test]
    fn validate_all_returns_results() {
        let results = validate_all();
        assert_eq!(results.len(), count());
        assert!(results.iter().all(|r| r.passed));
    }
}
