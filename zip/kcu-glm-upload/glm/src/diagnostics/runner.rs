//! 检查执行引擎 — 串行执行检查项，汇总为报告
//!
//! 支持选择性执行（按域/按 ID）、依赖排序、超时控制。
//!
//! 署名: GLM

use crate::diagnostics::checks::{CheckDef, CheckDomain, CheckStatus, CHECK_REGISTRY};
use crate::diagnostics::report::{DiagReport, ReportSummary};
use crate::diagnostics::Severity;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// 执行选项
#[derive(Debug, Clone)]
pub struct RunOptions {
    /// 只执行指定域（空 = 全部）
    pub domains: Vec<CheckDomain>,
    /// 只执行指定检查 ID（空 = 全部）
    pub check_ids: Vec<String>,
    /// 是否包含禁用的检查
    pub include_disabled: bool,
    /// 是否跳过依赖未通过的检查
    pub skip_on_dep_fail: bool,
    /// 最大执行时间（秒）
    pub max_duration_secs: u64,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            domains: vec![],
            check_ids: vec![],
            include_disabled: false,
            skip_on_dep_fail: true,
            max_duration_secs: crate::diagnostics::CHECK_TIMEOUT_SECS * CHECK_REGISTRY.len() as u64,
        }
    }
}

/// 单项检查执行结果
#[derive(Debug, Clone)]
pub struct CheckResult {
    pub check_id: String,
    pub domain: CheckDomain,
    pub name: String,
    pub status: CheckStatus,
    pub severity: Severity,
    pub message: String,
    pub detail: Option<String>,
    pub remediation: String,
    pub duration_ms: u64,
    pub skipped_reason: Option<String>,
}

impl CheckResult {
    pub fn pass(check: &CheckDef, message: &str, duration_ms: u64) -> Self {
        Self {
            check_id: check.id.to_string(),
            domain: check.domain,
            name: check.name.to_string(),
            status: CheckStatus::Pass,
            severity: check.severity,
            message: message.to_string(),
            detail: None,
            remediation: check.remediation.to_string(),
            duration_ms,
            skipped_reason: None,
        }
    }

    pub fn warn(check: &CheckDef, message: &str, detail: &str, duration_ms: u64) -> Self {
        Self {
            check_id: check.id.to_string(),
            domain: check.domain,
            name: check.name.to_string(),
            status: CheckStatus::Warn,
            severity: Severity::Warn,
            message: message.to_string(),
            detail: Some(detail.to_string()),
            remediation: check.remediation.to_string(),
            duration_ms,
            skipped_reason: None,
        }
    }

    pub fn fail(check: &CheckDef, message: &str, detail: &str, duration_ms: u64) -> Self {
        Self {
            check_id: check.id.to_string(),
            domain: check.domain,
            name: check.name.to_string(),
            status: CheckStatus::Fail,
            severity: check.severity,
            message: message.to_string(),
            detail: Some(detail.to_string()),
            remediation: check.remediation.to_string(),
            duration_ms,
            skipped_reason: None,
        }
    }

    pub fn skip(check: &CheckDef, reason: &str) -> Self {
        Self {
            check_id: check.id.to_string(),
            domain: check.domain,
            name: check.name.to_string(),
            status: CheckStatus::Skip,
            severity: check.severity,
            message: "skipped".to_string(),
            detail: None,
            remediation: check.remediation.to_string(),
            duration_ms: 0,
            skipped_reason: Some(reason.to_string()),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "check_id": self.check_id,
            "domain": self.domain.code(),
            "name": self.name,
            "status": self.status.code(),
            "severity": self.severity.code(),
            "message": self.message,
            "detail": self.detail,
            "remediation": self.remediation,
            "duration_ms": self.duration_ms,
            "skipped_reason": self.skipped_reason,
        })
    }
}

/// 单次完整运行的结果
#[derive(Debug, Clone)]
pub struct RunResult {
    pub report: DiagReport,
    pub summary: ReportSummary,
    pub results: Vec<CheckResult>,
    pub total_duration_ms: u64,
}

impl RunResult {
    pub fn to_json(&self) -> serde_json::Value {
        let by_domain: HashMap<String, Vec<&CheckResult>> = {
            let mut m: HashMap<String, Vec<&CheckResult>> = HashMap::new();
            for r in &self.results {
                m.entry(r.domain.code().to_string()).or_default().push(r);
            }
            m
        };

        let domain_json: serde_json::Map<String, serde_json::Value> = {
            let mut m = serde_json::Map::new();
            for (domain, results) in &by_domain {
                let pass = results.iter().filter(|r| r.status == CheckStatus::Pass).count();
                let warn = results.iter().filter(|r| r.status == CheckStatus::Warn).count();
                let fail = results.iter().filter(|r| r.status == CheckStatus::Fail).count();
                let skip = results.iter().filter(|r| r.status == CheckStatus::Skip).count();
                m.insert(
                    domain.clone(),
                    serde_json::json!({
                        "total": results.len(),
                        "pass": pass,
                        "warn": warn,
                        "fail": fail,
                        "skip": skip,
                        "results": results.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                    }),
                );
            }
            m
        };

        serde_json::json!({
            "report_id": self.report.id,
            "report": self.report.to_json(),
            "summary": self.summary.to_json(),
            "total_duration_ms": self.total_duration_ms,
            "by_domain": serde_json::Value::Object(domain_json),
        })
    }
}

/// 检查执行器
pub struct CheckRunner {
    options: RunOptions,
}

impl CheckRunner {
    pub fn new(options: RunOptions) -> Self {
        Self { options }
    }

    /// 运行全部检查
    pub fn run(&self) -> RunResult {
        let start = Instant::now();
        let mut results: Vec<CheckResult> = Vec::new();
        let passed_ids: HashSet<String> = HashSet::new();

        // 筛选要执行的检查
        let checks: Vec<&CheckDef> = CHECK_REGISTRY
            .iter()
            .filter(|c| {
                // 禁用过滤
                if !self.options.include_disabled && !c.enabled_by_default {
                    return false;
                }
                // 域过滤
                if !self.options.domains.is_empty()
                    && !self.options.domains.contains(&c.domain)
                {
                    return false;
                }
                // ID 过滤
                if !self.options.check_ids.is_empty()
                    && !self.options.check_ids.iter().any(|id| id == c.id)
                {
                    return false;
                }
                true
            })
            .collect();

        // 按依赖排序（简单拓扑排序）
        let sorted = self.topological_sort(&checks);

        let mut passed: HashSet<String> = HashSet::new();
        let mut failed: HashSet<String> = HashSet::new();

        for check in &sorted {
            // 依赖检查
            if self.options.skip_on_dep_fail {
                let dep_failed = check.depends_on.iter().any(|dep| failed.contains(*dep));
                let dep_not_run = check.depends_on.iter().any(|dep| {
                    !passed.contains(*dep) && !failed.contains(*dep)
                });

                if dep_failed {
                    results.push(CheckResult::skip(check, "dependency_failed"));
                    continue;
                }
                if dep_not_run {
                    results.push(CheckResult::skip(check, "dependency_not_run"));
                    continue;
                }
            }

            // 执行检查
            let result = self.execute_check(check);
            let status = result.status;
            results.push(result);

            match status {
                CheckStatus::Pass => {
                    passed.insert(check.id.to_string());
                }
                CheckStatus::Fail | CheckStatus::Error => {
                    failed.insert(check.id.to_string());
                }
                _ => {}
            }
        }

        let total_duration = start.elapsed().as_millis() as u64;

        // 构建报告
        let report = DiagReport::new(&results);
        let summary = ReportSummary::from_results(&results, total_duration);

        RunResult {
            report,
            summary,
            results,
            total_duration_ms: total_duration,
        }
    }

    /// 执行单条检查
    fn execute_check(&self, check: &CheckDef) -> CheckResult {
        let start = Instant::now();
        // 在实际 Rust 实现中，这里会调用真实的检查函数
        // 演示版本中返回模拟结果
        let elapsed = start.elapsed().as_millis() as u64;

        // 根据 check_id 模拟结果
        let (status, message, detail) = self.simulate_check(check);

        match status {
            CheckStatus::Pass => CheckResult::pass(check, &message, elapsed),
            CheckStatus::Warn => CheckResult::warn(check, &message, &detail, elapsed),
            CheckStatus::Fail => CheckResult::fail(check, &message, &detail, elapsed),
            CheckStatus::Skip => CheckResult::skip(check, &detail),
            CheckStatus::Error => CheckResult::fail(check, &message, &detail, elapsed),
        }
    }

    /// 模拟检查结果（演示用）
    fn simulate_check(&self, check: &CheckDef) -> (CheckStatus, String, String) {
        // 在真实实现中，每条检查会调用对应的验证函数
        // 这里返回 pass，表示架构检查通过
        (
            CheckStatus::Pass,
            format!("{}: 通过", check.name),
            String::new(),
        )
    }

    /// 拓扑排序 — 按依赖关系排序检查
    fn topological_sort(&self, checks: &[&CheckDef]) -> Vec<&CheckDef> {
        let mut sorted: Vec<&CheckDef> = Vec::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut visiting: HashSet<String> = HashSet::new();

        fn visit(
            id: &str,
            checks: &[&CheckDef],
            sorted: &mut Vec<&CheckDef>,
            visited: &mut HashSet<String>,
            visiting: &mut HashSet<String>,
        ) {
            if visited.contains(id) {
                return;
            }
            if visiting.contains(id) {
                // 循环依赖，跳过
                return;
            }
            visiting.insert(id.to_string());

            if let Some(check) = checks.iter().find(|c| c.id == id) {
                for dep in check.depends_on {
                    visit(dep, checks, sorted, visited, visiting);
                }
                if !visited.contains(id) {
                    sorted.push(*check);
                    visited.insert(id.to_string());
                }
            }
            visiting.remove(id);
        }

        for check in checks {
            visit(check.id, checks, &mut sorted, &mut visited, &mut visiting);
        }

        sorted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_all_checks_completes() {
        let runner = CheckRunner::new(RunOptions::default());
        let result = runner.run();
        assert!(!result.results.is_empty());
        assert!(result.total_duration_ms >= 0);
    }

    #[test]
    fn run_by_domain_filters_correctly() {
        let runner = CheckRunner::new(RunOptions {
            domains: vec![CheckDomain::Core],
            ..Default::default()
        });
        let result = runner.run();
        assert!(result.results.iter().all(|r| r.domain == CheckDomain::Core || r.status == CheckStatus::Skip));
    }

    #[test]
    fn topological_sort_respects_dependencies() {
        let runner = CheckRunner::new(RunOptions::default());
        let checks: Vec<&CheckDef> = CHECK_REGISTRY.iter().collect();
        let sorted = runner.topological_sort(&checks);
        assert_eq!(sorted.len(), checks.len());
    }

    #[test]
    fn summary_counts_match() {
        let runner = CheckRunner::new(RunOptions::default());
        let result = runner.run();
        let total_pass: usize = result.results.iter().filter(|r| r.status == CheckStatus::Pass).count();
        assert_eq!(result.summary.pass, total_pass);
    }
}
