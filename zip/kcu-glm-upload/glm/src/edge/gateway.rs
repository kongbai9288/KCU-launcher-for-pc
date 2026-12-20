//! 边缘网关 — 受控的远程 API 代理
//!
//! 允许已配对的局域网设备通过边缘网关访问启动器的 Outer 层 API。
//! 对齐 `plugins::api_catalog::Transport::OwnLocalBroker`：
//! 凭证操作和 Core 层 API 永远不经过边缘网关。
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::permissions::runtime::{PermissionStore, PermissionState};
use crate::permissions::audit::{AuditLog, AuditAction};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::collections::HashMap;

/// 网关配置
#[derive(Debug, Clone)]
pub struct GatewayConfig {
    /// 是否启用网关
    pub enabled: bool,
    /// 监听地址
    pub host: String,
    /// 监听端口
    pub port: u16,
    /// 允许代理的最大 API 层级（始终为 Outer）
    pub max_tier: GatewayTier,
    /// 请求超时
    pub timeout_secs: u64,
    /// 每设备速率限制（请求/分钟）
    pub rate_limit_per_min: u32,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host: "0.0.0.0".to_string(),
            port: 9877,
            max_tier: GatewayTier::Outer,
            timeout_secs: 15,
            rate_limit_per_min: 30,
        }
    }
}

/// 网关允许的 API 层级
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayTier {
    /// 仅 Outer 层（默认）
    Outer,
}

impl GatewayTier {
    pub fn code(&self) -> &'static str {
        match self {
            GatewayTier::Outer => "outer",
        }
    }
}

/// 代理决策结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyDecision {
    /// 允许代理
    Allowed,
    /// 设备未配对
    DeviceNotPaired,
    /// API 层级不允许（非 Outer 层）
    TierNotAllowed,
    /// 权限不足
    PermissionDenied,
    /// 速率超限
    RateLimited,
    /// 网关未启用
    GatewayDisabled,
    /// API 目标在黑名单中（凭证/Core 类）
    Blacklisted,
}

impl ProxyDecision {
    pub fn code(&self) -> &'static str {
        match self {
            ProxyDecision::Allowed => "allowed",
            ProxyDecision::DeviceNotPaired => "device_not_paired",
            ProxyDecision::TierNotAllowed => "tier_not_allowed",
            ProxyDecision::PermissionDenied => "permission_denied",
            ProxyDecision::RateLimited => "rate_limited",
            ProxyDecision::GatewayDisabled => "gateway_disabled",
            ProxyDecision::Blacklisted => "blacklisted",
        }
    }

    pub fn allowed(&self) -> bool {
        *self == ProxyDecision::Allowed
    }
}

/// 代理结果
#[derive(Debug, Clone)]
pub struct ProxyResult {
    pub decision: ProxyDecision,
    pub envelope: Envelope,
    pub device_id: String,
    pub api_target: String,
}

/// 永远不经过网关的 API 目标（黑名单）
///
/// 对齐 `api_catalog` 中 Core 层和凭证相关 API。
const GATEWAY_BLACKLIST: &[&str] = &[
    "auth.read_token_file",
    "auth.use_credential",
    "auth.consent",
    "storage.protected.read",
    "system.shutdown",
    "system.diagnostics",
    "config.write",
    "config.appearance.set",
    "update.apply",
    "update.policy.set",
    "plugin.certify",
    "plugin.load",
    "plugin.unload",
];

/// 设备速率窗口
struct RateWindow {
    timestamps: Vec<Instant>,
}

/// 边缘网关
pub struct EdgeGateway {
    config: Mutex<GatewayConfig>,
    paired_devices: Mutex<Vec<String>>,
    rate_windows: Mutex<HashMap<String, RateWindow>>,
    perm_store: Arc<PermissionStore>,
    audit_log: Arc<AuditLog>,
}

impl EdgeGateway {
    pub fn new(config: GatewayConfig, perm_store: Arc<PermissionStore>, audit_log: Arc<AuditLog>) -> Self {
        Self {
            config: Mutex::new(config),
            paired_devices: Mutex::new(Vec::new()),
            rate_windows: Mutex::new(HashMap::new()),
            perm_store,
            audit_log,
        }
    }

    /// 注册已配对设备
    pub fn register_device(&self, device_id: &str) {
        let mut devices = self.paired_devices.lock().unwrap();
        if !devices.iter().any(|d| d == device_id) && devices.len() < crate::edge::MAX_PAIRED_DEVICES {
            devices.push(device_id.to_string());
        }
    }

    /// 注销设备
    pub fn unregister_device(&self, device_id: &str) -> bool {
        let mut devices = self.paired_devices.lock().unwrap();
        let before = devices.len();
        devices.retain(|d| d != device_id);
        before != devices.len()
    }

    /// 列出已配对设备
    pub fn paired_devices(&self) -> Vec<String> {
        self.paired_devices.lock().unwrap().clone()
    }

    /// 代理决策 — 判断是否允许设备调用某个 API
    ///
    /// 决策流程：
    /// 1. 检查网关是否启用
    /// 2. 检查设备是否已配对
    /// 3. 检查 API 是否在黑名单中
    /// 4. 检查权限是否已授予
    /// 5. 检查速率限制
    pub fn decide(&self, device_id: &str, api_target: &str, plugin_id: &str) -> ProxyResult {
        let config = self.config.lock().unwrap().clone();
        let envelope = Envelope::new(Kind::Response, "edge.proxy")
            .with("device_id", device_id)
            .with("api_target", api_target);

        // 1. 网关是否启用
        if !config.enabled {
            return ProxyResult {
                decision: ProxyDecision::GatewayDisabled,
                envelope: envelope.clone().with_error("gateway_disabled"),
                device_id: device_id.to_string(),
                api_target: api_target.to_string(),
            };
        }

        // 2. 设备是否已配对
        let devices = self.paired_devices.lock().unwrap();
        if !devices.iter().any(|d| d == device_id) {
            self.audit_log.log(
                AuditAction::Blocked,
                plugin_id,
                "perm.lan.edge_proxy",
                Some(api_target),
                "device_not_paired",
                device_id,
            );
            return ProxyResult {
                decision: ProxyDecision::DeviceNotPaired,
                envelope: envelope.clone().with_error("device_not_paired"),
                device_id: device_id.to_string(),
                api_target: api_target.to_string(),
            };
        }
        drop(devices);

        // 3. 黑名单检查
        if GATEWAY_BLACKLIST.contains(&api_target) {
            self.audit_log.log(
                AuditAction::Blocked,
                plugin_id,
                "perm.lan.edge_proxy",
                Some(api_target),
                "blacklisted",
                device_id,
            );
            return ProxyResult {
                decision: ProxyDecision::Blacklisted,
                envelope: envelope.clone().with_error("blacklisted"),
                device_id: device_id.to_string(),
                api_target: api_target.to_string(),
            };
        }

        // 4. 权限检查
        let perm_state = self.perm_store.check_api(plugin_id, api_target);
        if perm_state != PermissionState::Granted {
            self.audit_log.log(
                AuditAction::Blocked,
                plugin_id,
                "perm.lan.edge_proxy",
                Some(api_target),
                "permission_denied",
                device_id,
            );
            return ProxyResult {
                decision: ProxyDecision::PermissionDenied,
                envelope: envelope.clone().with_error("permission_denied"),
                device_id: device_id.to_string(),
                api_target: api_target.to_string(),
            };
        }

        // 5. 速率限制
        if !self.check_rate(device_id, config.rate_limit_per_min) {
            self.audit_log.log(
                AuditAction::Blocked,
                plugin_id,
                "perm.lan.edge_proxy",
                Some(api_target),
                "rate_limited",
                device_id,
            );
            return ProxyResult {
                decision: ProxyDecision::RateLimited,
                envelope: envelope.clone().with_error("rate_limited"),
                device_id: device_id.to_string(),
                api_target: api_target.to_string(),
            };
        }

        // 记录审计
        self.audit_log.log(
            AuditAction::Check,
            plugin_id,
            "perm.lan.edge_proxy",
            Some(api_target),
            "allowed",
            device_id,
        );

        ProxyResult {
            decision: ProxyDecision::Allowed,
            envelope: envelope.with("result", "allowed"),
            device_id: device_id.to_string(),
            api_target: api_target.to_string(),
        }
    }

    /// 速率限制检查
    fn check_rate(&self, device_id: &str, limit: u32) -> bool {
        let mut windows = self.rate_windows.lock().unwrap();
        let now = Instant::now();
        let window_start = now - Duration::from_secs(60);

        let window = windows.entry(device_id.to_string()).or_insert_with(|| RateWindow {
            timestamps: Vec::new(),
        });

        window.timestamps.retain(|&t| t > window_start);

        if window.timestamps.len() >= limit as usize {
            return false;
        }

        window.timestamps.push(now);
        true
    }

    /// 更新配置
    pub fn update_config(&self, config: GatewayConfig) {
        *self.config.lock().unwrap() = config;
    }

    /// 获取配置
    pub fn config(&self) -> GatewayConfig {
        self.config.lock().unwrap().clone()
    }

    /// 网关统计
    pub fn stats(&self) -> serde_json::Value {
        let devices = self.paired_devices.lock().unwrap();
        let config = self.config.lock().unwrap();
        serde_json::json!({
            "enabled": config.enabled,
            "port": config.port,
            "paired_devices": devices.len(),
            "rate_limit_per_min": config.rate_limit_per_min,
            "blacklist_size": GATEWAY_BLACKLIST.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_gateway() -> EdgeGateway {
        let perm_store = Arc::new(PermissionStore::new());
        let audit_log = Arc::new(AuditLog::new());
        let gw = EdgeGateway::new(GatewayConfig::default(), perm_store, audit_log);
        gw.register_device("phone-001");
        gw
    }

    #[test]
    fn unpaired_device_rejected() {
        let gw = test_gateway();
        let result = gw.decide("unknown-device", "system.info", "p1");
        assert_eq!(result.decision, ProxyDecision::DeviceNotPaired);
    }

    #[test]
    fn blacklisted_api_rejected() {
        let gw = test_gateway();
        let result = gw.decide("phone-001", "auth.use_credential", "p1");
        assert_eq!(result.decision, ProxyDecision::Blacklisted);
    }

    #[test]
    fn blacklisted_shutdown_rejected() {
        let gw = test_gateway();
        let result = gw.decide("phone-001", "system.shutdown", "p1");
        assert_eq!(result.decision, ProxyDecision::Blacklisted);
    }

    #[test]
    fn allowed_api_passes() {
        let gw = test_gateway();
        // system.info 是 outer 层，无权限覆盖 → 默认允许
        let result = gw.decide("phone-001", "system.info", "p1");
        assert_eq!(result.decision, ProxyDecision::Allowed);
    }

    #[test]
    fn disabled_gateway_rejects_all() {
        let perm_store = Arc::new(PermissionStore::new());
        let audit_log = Arc::new(AuditLog::new());
        let config = GatewayConfig { enabled: false, ..Default::default() };
        let gw = EdgeGateway::new(config, perm_store, audit_log);
        gw.register_device("phone-001");
        let result = gw.decide("phone-001", "system.info", "p1");
        assert_eq!(result.decision, ProxyDecision::GatewayDisabled);
    }

    #[test]
    fn unregister_device() {
        let gw = test_gateway();
        assert!(gw.unregister_device("phone-001"));
        assert!(!gw.unregister_device("phone-001"));
    }
}
