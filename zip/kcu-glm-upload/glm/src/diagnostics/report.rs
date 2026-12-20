//! 报告系统 — 结构化报告生成与历史回溯
//!
//! 署名: GLM

use crate::diagnostics::checks::{CheckDomain, CheckStatus, CHECK_REGISTRY};
use crate::diagnostics::runner::CheckResult;
use std::collections::HashMap;

/// 诊断报告
#[derive(Debug, Clone)]
pub struct DiagReport {
    pub id: String,
    pub created_at: u64,
    pub total: usize,
    pub pass: usize,
    pub warn: usize,
    pub fail: usize,
    pub skip: usize,
    pub error: usize,
    pub blocking_fail: usize,
    pub by_domain: HashMap<CheckDomain, DomainStat>,
}

/// 域统计
#[derive(Debug, Clone)]
pub struct DomainStat {
    pub domain: CheckDomain,
    pub total: usize,
    pub pass: usize,
    pub warn: usize,
    pub fail: usize,
    pub skip: usize,
}

impl DiagReport {
    pub fn new(results: &[CheckResult]) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut by_domain: HashMap<CheckDomain, DomainStat> = HashMap::new();
        for d in CheckDomain::all() {
            by_domain.insert(d, DomainStat {
                domain: d,
                total: 0,
                pass: 0,
                warn: 0,
                fail: 0,
                skip: 0,
            });
        }

        let mut pass = 0;
        let mut warn = 0;
        let mut fail = 0;
        let mut skip = 0;
        let mut error = 0;

        for r in results {
            if let Some(stat) = by_domain.get_mut(&r.domain) {
                stat.total += 1;
                match r.status {
                    CheckStatus::Pass => { stat.pass += 1; pass += 1; }
                    CheckStatus::Warn => { stat.warn += 1; warn += 1; }
                    CheckStatus::Fail => { stat.fail += 1; fail += 1; }
                    CheckStatus::Skip => { stat.skip += 1; skip += 1; }
                    CheckStatus::Error => { error += 1; }
                }
            }
        }

        let blocking_fail = results
            .iter()
            .filter(|r| r.status == CheckStatus::Fail && r.severity.is_blocking())
            .count();

        let id = format!("diag_{:x}", now);

        Self {
            id,
            created_at: now,
            total: results.len(),
            pass,
            warn,
            fail,
            skip,
            error,
            blocking_fail,
            by_domain,
        }
    }

    pub fn overall_status(&self) -> &'static str {
        if self.blocking_fail > 0 {
            "critical"
        } else if self.fail > 0 {
            "degraded"
        } else if self.warn > 0 {
            "warning"
        } else {
            "healthy"
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        let domains: serde_json::Map<String, serde_json::Value> = {
            let mut m = serde_json::Map::new();
            for (domain, stat) in &self.by_domain {
                m.insert(
                    domain.code().to_string(),
                    serde_json::json!({
                        "total": stat.total,
                        "pass": stat.pass,
                        "warn": stat.warn,
                        "fail": stat.fail,
                        "skip": stat.skip,
                    }),
                );
            }
            m
        };

        serde_json::json!({
            "id": self.id,
            "created_at": self.created_at,
            "overall_status": self.overall_status(),
            "total": self.total,
            "pass": self.pass,
            "warn": self.warn,
            "fail": self.fail,
            "skip": self.skip,
            "error": self.error,
            "blocking_fail": self.blocking_fail,
            "by_domain": serde_json::Value::Object(domains),
        })
    }
}

/// 报告摘要 — 快速概览
#[derive(Debug, Clone)]
pub struct ReportSummary {
    pub overall_status: String,
    pub total_checks: usize,
    pub pass: usize,
    pub warn: usize,
    pub fail: usize,
    pub skip: usize,
    pub blocking: usize,
    pub duration_ms: u64,
    pub top_issues: Vec<String>,
}

impl ReportSummary {
    pub fn from_results(results: &[CheckResult], duration_ms: u64) -> Self {
        let pass = results.iter().filter(|r| r.status == CheckStatus::Pass).count();
        let warn = results.iter().filter(|r| r.status == CheckStatus::Warn).count();
        let fail = results.iter().filter(|r| r.status == CheckStatus::Fail).count();
        let skip = results.iter().filter(|r| r.status == CheckStatus::Skip).count();
        let blocking = results
            .iter()
            .filter(|r| r.status == CheckStatus::Fail && r.severity.is_blocking())
            .count();

        let overall = if blocking > 0 {
            "critical"
        } else if fail > 0 {
            "degraded"
        } else if warn > 0 {
            "warning"
        } else {
            "healthy"
        };

        let top_issues: Vec<String> = results
            .iter()
            .filter(|r| r.status == CheckStatus::Fail || r.status == CheckStatus::Warn)
            .take(5)
            .map(|r| format!("[{}] {}: {}", r.severity.code(), r.check_id, r.message))
            .collect();

        Self {
            overall_status: overall.to_string(),
            total_checks: results.len(),
            pass,
            warn,
            fail,
            skip,
            blocking,
            duration_ms,
            top_issues,
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "overall_status": self.overall_status,
            "total_checks": self.total_checks,
            "pass": self.pass,
            "warn": self.warn,
            "fail": self.fail,
            "skip": self.skip,
            "blocking": self.blocking,
            "duration_ms": self.duration_ms,
            "top_issues": self.top_issues,
        })
    }
}

/// 报告历史 — 存储多次运行结果
pub struct ReportHistory {
    reports: Vec<(DiagReport, ReportSummary)>,
    max_size: usize,
}

impl ReportHistory {
    pub fn new() -> Self {
        Self {
            reports: Vec::new(),
            max_size: crate::diagnostics::MAX_REPORTS,
        }
    }

    pub fn add(&mut self, report: DiagReport, summary: ReportSummary) {
        self.reports.push((report, summary));
        if self.reports.len() > self.max_size {
            self.reports.remove(0);
        }
    }

    pub fn latest(&self) -> Option<&(DiagReport, ReportSummary)> {
        self.reports.last()
    }

    pub fn get(&self, id: &str) -> Option<&(DiagReport, ReportSummary)> {
        self.reports.iter().find(|(r, _)| r.id == id)
    }

    pub fn list(&self) -> Vec<&DiagReport> {
        self.reports.iter().map(|(r, _)| r).collect()
    }

    pub fn count(&self) -> usize {
        self.reports.len()
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "count": self.reports.len(),
            "max_size": self.max_size,
            "reports": self.reports.iter().map(|(r, s)| {
                serde_json::json!({
                    "report": r.to_json(),
                    "summary": s.to_json(),
                })
            }).collect::<Vec<_>>(),
        })
    }
}

impl Default for ReportHistory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::checks::find;

    #[test]
    fn report_from_empty_results() {
        let report = DiagReport::new(&[]);
        assert_eq!(report.total, 0);
        assert_eq!(report.overall_status(), "healthy");
    }

    #[test]
    fn summary_counts_correctly() {
        let check = find("diag.core.envelope_format").unwrap();
        let results = vec![
            CheckResult::pass(check, "ok", 10),
            CheckResult::pass(check, "ok", 5),
        ];
        let summary = ReportSummary::from_results(&results, 15);
        assert_eq!(summary.pass, 2);
        assert_eq!(summary.overall_status, "healthy");
    }

    #[test]
    fn history_stores_reports() {
        let mut history = ReportHistory::new();
        let report = DiagReport::new(&[]);
        let summary = ReportSummary::from_results(&[], 0);
        history.add(report, summary);
        assert_eq!(history.count(), 1);
        assert!(history.latest().is_some());
    }
}
