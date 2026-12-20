//! 威胁降速控制器 — 外部威胁检测 + 分级降速 + 断路器
//!
//! 当检测到外部威胁时，保护内核并降低第三方调用和 MCP 处理速度。
//!
//! ## 三级保护模式
//!
//! | 模式 | 触发条件 | 内核保护 | 第三方降速 | MCP 降速 |
//! |------|---------|---------|-----------|---------|
//! | Normal | 正常态 | 无限制 | 无延迟 | 无延迟 |
//! | Degraded | 异常请求率/可疑模式 | 限制外部访问 | 100-500ms 延迟 | 200-1000ms 延迟 |
//! | Lockdown | 安全事件/暴力攻击 | 仅 Owner 访问 | 拒绝 | 拒绝 |
//!
//! ## 威胁检测信号
//!
//! 1. **请求洪流** — 单 IP/设备/插件 在短时间内发送大量请求
//! 2. **认证失败洪流** — 短时间内大量认证失败（暴力破解）
//! 3. **权限拒绝洪流** — 短时间内大量权限被拒绝（越权尝试）
//! 4. **外部安全事件** — 由 auto_destruct / panic_handler 触发
//! 5. **手动触发** — 运维人员手动降级
//!
//! ## 断路器模式
//!
//! ```
//! Closed (正常) → 错误率 > 阈值 → Open (熔断)
//!                                     ↓ 冷却时间后
//! Half-Open (试探) → 成功 → Closed
//!                     → 失败 → Open
//! ```
//!
//! 署名: GLM

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 保护模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectionMode {
    /// 正常态 — 无限制
    Normal,
    /// 降级态 — 限制外部访问 + 延迟第三方/MCP
    Degraded,
    /// 锁定态 — 仅 Owner 访问，拒绝第三方/MCP
    Lockdown,
}

impl ProtectionMode {
    pub fn code(&self) -> &'static str {
        match self {
            ProtectionMode::Normal => "normal",
            ProtectionMode::Degraded => "degraded",
            ProtectionMode::Lockdown => "lockdown",
        }
    }

    /// 是否允许第三方调用
    pub fn allows_third_party(&self) -> bool {
        matches!(self, ProtectionMode::Normal | ProtectionMode::Degraded)
    }

    /// 是否允许 MCP 调用
    pub fn allows_mcp(&self) -> bool {
        matches!(self, ProtectionMode::Normal | ProtectionMode::Degraded)
    }

    /// 是否允许外部设备调用
    pub fn allows_external(&self) -> bool {
        matches!(self, ProtectionMode::Normal | ProtectionMode::Degraded)
    }
}

/// 威胁级别
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreatLevel {
    /// 无威胁
    None,
    /// 低 — 可疑活动
    Low,
    /// 中 — 持续异常
    Medium,
    /// 高 — 攻击模式
    High,
    /// 严重 — 安全事件
    Critical,
}

impl ThreatLevel {
    pub fn code(&self) -> &'static str {
        match self {
            ThreatLevel::None => "none",
            ThreatLevel::Low => "low",
            ThreatLevel::Medium => "medium",
            ThreatLevel::High => "high",
            ThreatLevel::Critical => "critical",
        }
    }

    /// 根据威胁级别推断保护模式
    pub fn recommended_mode(&self) -> ProtectionMode {
        match self {
            ThreatLevel::None | ThreatLevel::Low => ProtectionMode::Normal,
            ThreatLevel::Medium => ProtectionMode::Degraded,
            ThreatLevel::High | ThreatLevel::Critical => ProtectionMode::Lockdown,
        }
    }
}

/// 断路器状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    /// 关闭 — 正常放行
    Closed,
    /// 打开 — 熔断，拒绝请求
    Open,
    /// 半开 — 试探性放行
    HalfOpen,
}

impl CircuitState {
    pub fn code(&self) -> &'static str {
        match self {
            CircuitState::Closed => "closed",
            CircuitState::Open => "open",
            CircuitState::HalfOpen => "half_open",
        }
    }
}

/// 调用来源分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallSource {
    /// 内部调用（Owner / 系统级）
    Internal,
    /// 第三方插件调用
    ThirdParty,
    /// MCP 调用
    Mcp,
    /// 外部设备调用（边缘网关）
    External,
}

impl CallSource {
    pub fn code(&self) -> &'static str {
        match self {
            CallSource::Internal => "internal",
            CallSource::ThirdParty => "third_party",
            CallSource::Mcp => "mcp",
            CallSource::External => "external",
        }
    }

    /// 在 Lockdown 模式下是否被拒绝
    pub fn rejected_in_lockdown(&self) -> bool {
        matches!(self, CallSource::ThirdParty | CallSource::Mcp | CallSource::External)
    }

    /// 在 Degraded 模式下的延迟（毫秒）
    pub fn degraded_delay_ms(&self) -> u64 {
        match self {
            CallSource::Internal => 0,
            CallSource::ThirdParty => 200,
            CallSource::Mcp => 500,
            CallSource::External => 300,
        }
    }

    /// 在 Lockdown 模式下是否被拒绝（除 Internal）
    pub fn locked_out(&self, mode: ProtectionMode) -> bool {
        match mode {
            ProtectionMode::Normal => false,
            ProtectionMode::Degraded => false,
            ProtectionMode::Lockdown => self.rejected_in_lockdown(),
        }
    }
}

/// 威胁事件
#[derive(Debug, Clone)]
pub struct ThreatEvent {
    pub timestamp: u64,
    pub source: String,
    pub threat_level: ThreatLevel,
    pub signal: String,
    pub details: String,
}

/// 降速决策
#[derive(Debug, Clone)]
pub struct ThrottleDecision {
    /// 是否允许
    pub allowed: bool,
    /// 应施加的延迟（毫秒）
    pub delay_ms: u64,
    /// 当前保护模式
    pub mode: ProtectionMode,
    /// 断路器状态
    pub circuit: CircuitState,
    /// 拒绝原因（如果不允许）
    pub reason: Option<String>,
}

impl ThrottleDecision {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "allowed": self.allowed,
            "delay_ms": self.delay_ms,
            "mode": self.mode.code(),
            "circuit": self.circuit.code(),
            "reason": self.reason,
        })
    }
}

/// 来源统计窗口
struct SourceWindow {
    /// 请求时间戳列表
    requests: Vec<Instant>,
    /// 失败次数
    failures: u32,
    /// 成功次数
    successes: u32,
    /// 连续失败次数
    consecutive_failures: u32,
    /// 断路器状态
    circuit: CircuitState,
    /// 断路器打开时间
    circuit_opened_at: Option<Instant>,
}

impl SourceWindow {
    fn new() -> Self {
        Self {
            requests: Vec::new(),
            failures: 0,
            successes: 0,
            consecutive_failures: 0,
            circuit: CircuitState::Closed,
            circuit_opened_at: None,
        }
    }

    fn error_rate(&self) -> f64 {
        let total = self.failures + self.successes;
        if total == 0 { 0.0 } else { self.failures as f64 / total as f64 }
    }
}

/// 降速配置
#[derive(Debug, Clone)]
pub struct ThrottleConfig {
    /// 是否启用
    pub enabled: bool,
    /// 洪流检测窗口（秒）
    pub flood_window_secs: u64,
    /// 洪流阈值（窗口内最大请求数）
    pub flood_threshold: u32,
    /// 认证失败洪流阈值
    pub auth_fail_threshold: u32,
    /// 权限拒绝洪流阈值
    pub perm_deny_threshold: u32,
    /// 断路器打开阈值（连续失败次数）
    pub circuit_open_threshold: u32,
    /// 断路器冷却时间（秒）
    pub circuit_cooldown_secs: u64,
    /// 断路器半开探测数
    pub circuit_half_open_probes: u32,
    /// Degraded 模式自动恢复时间（秒）
    pub degraded_recovery_secs: u64,
    /// Lockdown 模式自动恢复时间（秒，0 = 不自动恢复）
    pub lockdown_recovery_secs: u64,
}

impl Default for ThrottleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            flood_window_secs: 10,
            flood_threshold: 50,
            auth_fail_threshold: 5,
            perm_deny_threshold: 10,
            circuit_open_threshold: 10,
            circuit_cooldown_secs: 30,
            circuit_half_open_probes: 3,
            degraded_recovery_secs: 60,
            lockdown_recovery_secs: 0, // 不自动恢复，需要手动解除
        }
    }
}

impl ThrottleConfig {
    pub fn production() -> Self {
        Self::default()
    }

    /// 高安全模式 — 更严格的阈值
    pub fn high_security() -> Self {
        Self {
            enabled: true,
            flood_window_secs: 5,
            flood_threshold: 20,
            auth_fail_threshold: 3,
            perm_deny_threshold: 5,
            circuit_open_threshold: 5,
            circuit_cooldown_secs: 60,
            circuit_half_open_probes: 1,
            degraded_recovery_secs: 120,
            lockdown_recovery_secs: 0,
        }
    }
}

/// 降速状态快照
pub struct ThrottleState {
    pub mode: ProtectionMode,
    pub threat_level: ThreatLevel,
    pub total_evaluated: u64,
    pub total_allowed: u64,
    pub total_denied: u64,
    pub total_delayed: u64,
    pub circuit_breakers: HashMap<String, CircuitState>,
    pub active_threats: Vec<ThreatEvent>,
}

/// 威胁降速控制器
pub struct ThrottleController {
    config: Mutex<ThrottleConfig>,
    mode: Mutex<ProtectionMode>,
    threat_level: Mutex<ThreatLevel>,
    // 每来源的统计窗口
    windows: Mutex<HashMap<String, SourceWindow>>,
    // 威胁事件历史
    threat_events: Mutex<Vec<ThreatEvent>>,
    // 模式切换时间
    mode_since: Mutex<Instant>,
    // 统计
    total_evaluated: Mutex<u64>,
    total_allowed: Mutex<u64>,
    total_denied: Mutex<u64>,
    total_delayed: Mutex<u64>,
}

impl ThrottleController {
    pub fn new(config: ThrottleConfig) -> Self {
        Self {
            config: Mutex::new(config),
            mode: Mutex::new(ProtectionMode::Normal),
            threat_level: Mutex::new(ThreatLevel::None),
            windows: Mutex::new(HashMap::new()),
            threat_events: Mutex::new(Vec::new()),
            mode_since: Mutex::new(Instant::now()),
            total_evaluated: Mutex::new(0),
            total_allowed: Mutex::new(0),
            total_denied: Mutex::new(0),
            total_delayed: Mutex::new(0),
        }
    }

    pub fn production() -> Self {
        Self::new(ThrottleConfig::production())
    }

    /// 评估调用请求 — 返回降速决策
    ///
    /// 这是核心方法，每次第三方/MCP/外部调用前调用：
    /// 1. 检查当前保护模式
    /// 2. 检查断路器状态
    /// 3. 检查洪流检测
    /// 4. 返回允许/拒绝/延迟决策
    pub fn evaluate(&self, source: CallSource, source_id: &str) -> ThrottleDecision {
        let config = self.config.lock().unwrap().clone();
        let mode = *self.mode.lock().unwrap();

        *self.total_evaluated.lock().unwrap() += 1;

        // 1. Lockdown 模式 — 拒绝非内部调用
        if mode == ProtectionMode::Lockdown && source.locked_out(mode) {
            *self.total_denied.lock().unwrap() += 1;
            return ThrottleDecision {
                allowed: false,
                delay_ms: 0,
                mode,
                circuit: CircuitState::Open,
                reason: Some("lockdown_mode_active".to_string()),
            };
        }

        // 2. 断路器检查
        let circuit = self.check_circuit(source_id, &config);

        if circuit == CircuitState::Open {
            *self.total_denied.lock().unwrap() += 1;
            return ThrottleDecision {
                allowed: false,
                delay_ms: 0,
                mode,
                circuit,
                reason: Some("circuit_breaker_open".to_string()),
            };
        }

        // 3. 洪流检测
        let flood_detected = self.check_flood(source_id, &config);

        if flood_detected {
            // 洪流检测到 → 升级威胁级别
            self.report_threat(source_id, ThreatLevel::Medium, "flood_detected", "请求洪流检测到");
            *self.total_denied.lock().unwrap() += 1;
            return ThrottleDecision {
                allowed: false,
                delay_ms: 0,
                mode,
                circuit: CircuitState::Open,
                reason: Some("flood_detected".to_string()),
            };
        }

        // 4. Degraded 模式 — 施加延迟
        let delay_ms = if mode == ProtectionMode::Degraded {
            source.degraded_delay_ms()
        } else {
            0
        };

        if delay_ms > 0 {
            *self.total_delayed.lock().unwrap() += 1;
        }

        // 5. 记录请求
        self.record_request(source_id);

        *self.total_allowed.lock().unwrap() += 1;

        ThrottleDecision {
            allowed: true,
            delay_ms,
            mode,
            circuit,
            reason: None,
        }
    }

    /// 记录调用成功
    pub fn record_success(&self, source_id: &str) {
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);
        window.successes += 1;
        window.consecutive_failures = 0;

        // 半开状态 → 关闭
        if window.circuit == CircuitState::HalfOpen {
            window.circuit = CircuitState::Closed;
            window.circuit_opened_at = None;
        }
    }

    /// 记录调用失败
    pub fn record_failure(&self, source_id: &str) {
        let config = self.config.lock().unwrap();
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);
        window.failures += 1;
        window.consecutive_failures += 1;

        // 连续失败超过阈值 → 打开断路器
        if window.consecutive_failures >= config.circuit_open_threshold {
            window.circuit = CircuitState::Open;
            window.circuit_opened_at = Some(Instant::now());
        }
    }

    /// 记录认证失败
    pub fn record_auth_failure(&self, source_id: &str) {
        let config = self.config.lock().unwrap();
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);

        // 认证失败也计入失败
        window.failures += 1;
        window.consecutive_failures += 1;

        // 认证失败超过阈值 → 升级到 Degraded
        if window.failures >= config.auth_fail_threshold {
            drop(windows);
            drop(config);
            self.report_threat(source_id, ThreatLevel::High, "auth_failure_flood", "认证失败洪流");
            self.set_mode(ProtectionMode::Degraded);
        }
    }

    /// 记录权限拒绝
    pub fn record_perm_denial(&self, source_id: &str) {
        let config = self.config.lock().unwrap();
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);

        // 权限拒绝也计入失败
        window.failures += 1;
        window.consecutive_failures += 1;

        // 权限拒绝超过阈值 → 升级到 Degraded
        if window.failures >= config.perm_deny_threshold {
            drop(windows);
            drop(config);
            self.report_threat(source_id, ThreatLevel::High, "perm_denial_flood", "权限拒绝洪流");
            self.set_mode(ProtectionMode::Degraded);
        }
    }

    /// 报告威胁事件
    pub fn report_threat(&self, source: &str, level: ThreatLevel, signal: &str, details: &str) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let event = ThreatEvent {
            timestamp: now,
            source: source.to_string(),
            threat_level: level,
            signal: signal.to_string(),
            details: details.to_string(),
        };

        {
            let mut events = self.threat_events.lock().unwrap();
            events.push(event);
            if events.len() > 256 {
                events.remove(0);
            }
        }

        // 根据威胁级别升级保护模式
        let recommended = level.recommended_mode();
        let current = *self.mode.lock().unwrap();

        // 只升级不降级（降级由定时恢复处理）
        if recommended as u8 > current as u8 {
            self.set_mode(recommended);
        }

        // 更新威胁级别
        let mut tl = self.threat_level.lock().unwrap();
        if level as u8 > *tl as u8 {
            *tl = level;
        }
    }

    /// 外部安全事件触发
    pub fn on_security_event(&self, event_type: &str) {
        let level = match event_type {
            "credential_leak" => ThreatLevel::Critical,
            "permission_violation" => ThreatLevel::High,
            "external_threat" => ThreatLevel::High,
            "panic" => ThreatLevel::Medium,
            _ => ThreatLevel::Low,
        };
        self.report_threat("system", level, event_type, "安全事件触发");
    }

    /// 手动设置保护模式
    pub fn set_mode(&self, mode: ProtectionMode) {
        let mut current = self.mode.lock().unwrap();
        if *current != mode {
            *current = mode;
            *self.mode_since.lock().unwrap() = Instant::now();
        }
    }

    /// 手动恢复到 Normal
    pub fn recover(&self) {
        self.set_mode(ProtectionMode::Normal);
        *self.threat_level.lock().unwrap() = ThreatLevel::None;
    }

    /// 获取当前保护模式
    pub fn mode(&self) -> ProtectionMode {
        *self.mode.lock().unwrap()
    }

    /// 获取当前威胁级别
    pub fn threat_level(&self) -> ThreatLevel {
        *self.threat_level.lock().unwrap()
    }

    /// 断路器检查
    fn check_circuit(&self, source_id: &str, config: &ThrottleConfig) -> CircuitState {
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);

        match window.circuit {
            CircuitState::Closed => CircuitState::Closed,
            CircuitState::Open => {
                // 检查冷却时间是否已过
                if let Some(opened_at) = window.circuit_opened_at {
                    let elapsed = opened_at.elapsed();
                    if elapsed >= Duration::from_secs(config.circuit_cooldown_secs) {
                        // 冷却时间到 → 半开
                        window.circuit = CircuitState::HalfOpen;
                        return CircuitState::HalfOpen;
                    }
                }
                CircuitState::Open
            }
            CircuitState::HalfOpen => CircuitState::HalfOpen,
        }
    }

    /// 洪流检测
    fn check_flood(&self, source_id: &str, config: &ThrottleConfig) -> bool {
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);

        let now = Instant::now();
        let window_start = now - Duration::from_secs(config.flood_window_secs);

        // 清理窗口外的请求
        window.requests.retain(|&t| t > window_start);

        // 检查是否超过阈值
        window.requests.len() >= config.flood_threshold as usize
    }

    /// 记录请求
    fn record_request(&self, source_id: &str) {
        let mut windows = self.windows.lock().unwrap();
        let window = windows.entry(source_id.to_string()).or_insert_with(SourceWindow::new);
        window.requests.push(Instant::now());
    }

    /// 自动恢复检查 — 应定时调用
    pub fn check_auto_recovery(&self) {
        let config = self.config.lock().unwrap().clone();
        let mode = *self.mode.lock().unwrap();
        let mode_since = *self.mode_since.lock().unwrap();
        let elapsed = mode_since.elapsed();

        match mode {
            ProtectionMode::Degraded => {
                if config.degraded_recovery_secs > 0
                    && elapsed >= Duration::from_secs(config.degraded_recovery_secs)
                {
                    // 检查是否有新的威胁事件
                    let events = self.threat_events.lock().unwrap();
                    let has_recent = events.iter().any(|e| {
                        let event_age = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0)
                            .saturating_sub(e.timestamp);
                        event_age < config.degraded_recovery_secs
                    });

                    if !has_recent {
                        drop(events);
                        self.recover();
                    }
                }
            }
            ProtectionMode::Lockdown => {
                if config.lockdown_recovery_secs > 0
                    && elapsed >= Duration::from_secs(config.lockdown_recovery_secs)
                {
                    self.set_mode(ProtectionMode::Degraded);
                }
            }
            ProtectionMode::Normal => {}
        }
    }

    /// 获取状态快照
    pub fn state(&self) -> ThrottleState {
        let windows = self.windows.lock().unwrap();
        let mode = *self.mode.lock().unwrap();
        let threat_level = *self.threat_level.lock().unwrap();
        let events = self.threat_events.lock().unwrap();

        let circuit_breakers: HashMap<String, CircuitState> = windows
            .iter()
            .map(|(k, v)| (k.clone(), v.circuit))
            .collect();

        ThrottleState {
            mode,
            threat_level,
            total_evaluated: *self.total_evaluated.lock().unwrap(),
            total_allowed: *self.total_allowed.lock().unwrap(),
            total_denied: *self.total_denied.lock().unwrap(),
            total_delayed: *self.total_delayed.lock().unwrap(),
            circuit_breakers,
            active_threats: events.iter().rev().take(10).cloned().collect(),
        }
    }

    /// 获取统计 JSON
    pub fn stats(&self) -> serde_json::Value {
        let state = self.state();
        let config = self.config.lock().unwrap();

        serde_json::json!({
            "enabled": config.enabled,
            "mode": state.mode.code(),
            "threat_level": state.threat_level.code(),
            "flood_window_secs": config.flood_window_secs,
            "flood_threshold": config.flood_threshold,
            "circuit_open_threshold": config.circuit_open_threshold,
            "circuit_cooldown_secs": config.circuit_cooldown_secs,
            "total_evaluated": state.total_evaluated,
            "total_allowed": state.total_allowed,
            "total_denied": state.total_denied,
            "total_delayed": state.total_delayed,
            "deny_rate": if state.total_evaluated > 0 {
                format!("{:.1}%", state.total_denied as f64 / state.total_evaluated as f64 * 100.0)
            } else {
                "0%".to_string()
            },
            "circuit_breakers": state.circuit_breakers.iter()
                .map(|(k, v)| (k.clone(), v.code()))
                .collect::<HashMap<_, _>>(),
            "active_threats": state.active_threats.iter().map(|e| {
                serde_json::json!({
                    "timestamp": e.timestamp,
                    "source": e.source,
                    "level": e.threat_level.code(),
                    "signal": e.signal,
                    "details": e.details,
                })
            }).collect::<Vec<_>>(),
        })
    }

    /// 获取配置
    pub fn config(&self) -> ThrottleConfig {
        self.config.lock().unwrap().clone()
    }

    /// 更新配置
    pub fn update_config(&self, config: ThrottleConfig) {
        *self.config.lock().unwrap() = config;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_controller() -> ThrottleController {
        ThrottleController::new(ThrottleConfig {
            flood_threshold: 5,
            flood_window_secs: 10,
            circuit_open_threshold: 3,
            circuit_cooldown_secs: 1,
            auth_fail_threshold: 3,
            perm_deny_threshold: 3,
            ..Default::default()
        })
    }

    #[test]
    fn normal_mode_allows_all() {
        let tc = test_controller();
        let decision = tc.evaluate(CallSource::ThirdParty, "plugin-1");
        assert!(decision.allowed);
        assert_eq!(decision.mode, ProtectionMode::Normal);
        assert_eq!(decision.delay_ms, 0);
    }

    #[test]
    fn lockdown_rejects_third_party() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Lockdown);
        let decision = tc.evaluate(CallSource::ThirdParty, "plugin-1");
        assert!(!decision.allowed);
        assert_eq!(decision.reason, Some("lockdown_mode_active".to_string()));
    }

    #[test]
    fn lockdown_allows_internal() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Lockdown);
        let decision = tc.evaluate(CallSource::Internal, "owner");
        assert!(decision.allowed);
    }

    #[test]
    fn degraded_adds_delay() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Degraded);
        let decision = tc.evaluate(CallSource::Mcp, "mcp-1");
        assert!(decision.allowed);
        assert!(decision.delay_ms > 0);
        // MCP 在 Degraded 下有 500ms 延迟
        assert_eq!(decision.delay_ms, 500);
    }

    #[test]
    fn degraded_delays_third_party_less_than_mcp() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Degraded);
        let tp_decision = tc.evaluate(CallSource::ThirdParty, "p1");
        let mcp_decision = tc.evaluate(CallSource::Mcp, "m1");
        // MCP 延迟 > 第三方延迟
        assert!(mcp_decision.delay_ms > tp_decision.delay_ms);
    }

    #[test]
    fn flood_detection() {
        let tc = ThrottleController::new(ThrottleConfig {
            flood_threshold: 3,
            flood_window_secs: 10,
            ..Default::default()
        });
        // 发送 3 个请求
        for _ in 0..3 {
            tc.evaluate(CallSource::ThirdParty, "flood-src");
        }
        // 第 4 个应该被洪流检测拒绝
        let decision = tc.evaluate(CallSource::ThirdParty, "flood-src");
        assert!(!decision.allowed);
        assert_eq!(decision.reason, Some("flood_detected".to_string()));
    }

    #[test]
    fn circuit_breaker_opens() {
        let tc = test_controller();
        // 连续失败 3 次
        for _ in 0..3 {
            tc.record_failure("fail-src");
        }
        // 断路器应该打开
        let decision = tc.evaluate(CallSource::ThirdParty, "fail-src");
        assert!(!decision.allowed);
        assert_eq!(decision.circuit, CircuitState::Open);
    }

    #[test]
    fn auth_failure_flood_escalates_to_degraded() {
        let tc = test_controller();
        for _ in 0..3 {
            tc.record_auth_failure("brute-src");
        }
        assert_eq!(tc.mode(), ProtectionMode::Degraded);
    }

    #[test]
    fn perm_denial_flood_escalates() {
        let tc = test_controller();
        for _ in 0..3 {
            tc.record_perm_denial("attacker");
        }
        assert_eq!(tc.mode(), ProtectionMode::Degraded);
    }

    #[test]
    fn security_event_triggers_lockdown() {
        let tc = test_controller();
        tc.on_security_event("credential_leak");
        assert_eq!(tc.mode(), ProtectionMode::Lockdown);
        assert_eq!(tc.threat_level(), ThreatLevel::Critical);
    }

    #[test]
    fn recover_resets_to_normal() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Lockdown);
        tc.recover();
        assert_eq!(tc.mode(), ProtectionMode::Normal);
        assert_eq!(tc.threat_level(), ThreatLevel::None);
    }

    #[test]
    fn stats_reports_state() {
        let tc = test_controller();
        tc.evaluate(CallSource::ThirdParty, "p1");
        tc.evaluate(CallSource::Mcp, "m1");
        let stats = tc.stats();
        assert_eq!(stats["total_evaluated"], 2);
        assert_eq!(stats["total_allowed"], 2);
    }

    #[test]
    fn internal_not_delayed_in_degraded() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Degraded);
        let decision = tc.evaluate(CallSource::Internal, "owner");
        assert_eq!(decision.delay_ms, 0);
    }

    #[test]
    fn external_source_delayed_in_degraded() {
        let tc = test_controller();
        tc.set_mode(ProtectionMode::Degraded);
        let decision = tc.evaluate(CallSource::External, "phone-1");
        assert!(decision.delay_ms > 0);
    }

    #[test]
    fn high_security_config_stricter() {
        let config = ThrottleConfig::high_security();
        let default = ThrottleConfig::default();
        assert!(config.flood_threshold < default.flood_threshold);
        assert!(config.auth_fail_threshold < default.auth_fail_threshold);
    }
}
