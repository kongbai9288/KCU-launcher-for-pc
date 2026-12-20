//! 设备发现 — LAN 设备发现与配对（扩展 `core::lan_channel`）
//!
//! 对齐 `lan_channel.rs` 的状态机：discover → pair → transfer → close
//! 在此基础上增加设备注册表、配对码管理和设备状态跟踪。
//!
//! 署名: GLM

use crate::core::envelope::derive_id;
use crate::edge::{MAX_PAIRED_DEVICES, EDGE_SCHEMA};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 设备状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    /// 已发现但未配对
    Discovered,
    /// 配对中
    Pairing,
    /// 已配对
    Paired,
    /// 离线
    Offline,
}

impl DeviceStatus {
    pub fn code(&self) -> &'static str {
        match self {
            DeviceStatus::Discovered => "discovered",
            DeviceStatus::Pairing => "pairing",
            DeviceStatus::Paired => "paired",
            DeviceStatus::Offline => "offline",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "discovered" => Some(DeviceStatus::Discovered),
            "pairing" => Some(DeviceStatus::Pairing),
            "paired" => Some(DeviceStatus::Paired),
            "offline" => Some(DeviceStatus::Offline),
            _ => None,
        }
    }
}

/// 设备信息
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    /// 设备 ID（唯一标识）
    pub device_id: String,
    /// 设备名称
    pub name: String,
    /// 设备类型
    pub device_type: DeviceType,
    /// 状态
    pub status: DeviceStatus,
    /// IP 地址
    pub ip_address: String,
    /// 最后活跃时间（Unix 秒）
    pub last_seen: u64,
    /// 配对时间
    pub paired_at: Option<u64>,
}

/// 设备类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceType {
    /// 手机
    Phone,
    /// 平板
    Tablet,
    /// PC
    Pc,
    /// 其他
    Other,
}

impl DeviceType {
    pub fn code(&self) -> &'static str {
        match self {
            DeviceType::Phone => "phone",
            DeviceType::Tablet => "tablet",
            DeviceType::Pc => "pc",
            DeviceType::Other => "other",
        }
    }
}

impl DeviceInfo {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "device_id": self.device_id,
            "name": self.name,
            "device_type": self.device_type.code(),
            "status": self.status.code(),
            "ip_address": self.ip_address,
            "last_seen": self.last_seen,
            "paired_at": self.paired_at,
        })
    }
}

/// 配对码
#[derive(Debug, Clone)]
pub struct PairingCode {
    /// 配对码值（6 位数字，对齐 lan_channel 的 pair_code）
    pub code: String,
    /// 关联的设备 ID
    pub device_id: String,
    /// 创建时间
    pub issued_at: Instant,
    /// 过期时间（秒）
    pub ttl_secs: u64,
}

/// 配对结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairResult {
    /// 配对成功
    Paired,
    /// 配对码无效或过期
    InvalidCode,
    /// 设备已配对
    AlreadyPaired,
    /// 配对设备数已满
    MaxDevicesReached,
    /// 设备未知
    UnknownDevice,
}

impl PairResult {
    pub fn code(&self) -> &'static str {
        match self {
            PairResult::Paired => "paired",
            PairResult::InvalidCode => "invalid_code",
            PairResult::AlreadyPaired => "already_paired",
            PairResult::MaxDevicesReached => "max_devices_reached",
            PairResult::UnknownDevice => "unknown_device",
        }
    }
}

/// 设备注册表 — 管理所有发现和配对的设备
pub struct DeviceRegistry {
    devices: Mutex<HashMap<String, DeviceInfo>>,
    pairing_codes: Mutex<HashMap<String, PairingCode>>,
}

impl DeviceRegistry {
    pub fn new() -> Self {
        Self {
            devices: Mutex::new(HashMap::new()),
            pairing_codes: Mutex::new(HashMap::new()),
        }
    }

    /// 发现新设备（discover 阶段）
    pub fn discover(&self, device_id: &str, name: &str, device_type: DeviceType, ip: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut devices = self.devices.lock().unwrap();
        devices.entry(device_id.to_string()).and_modify(|d| {
            d.last_seen = now;
            d.status = DeviceStatus::Discovered;
        }).or_insert(DeviceInfo {
            device_id: device_id.to_string(),
            name: name.to_string(),
            device_type,
            status: DeviceStatus::Discovered,
            ip_address: ip.to_string(),
            last_seen: now,
            paired_at: None,
        });
    }

    /// 生成配对码（pair 阶段）
    pub fn issue_pairing_code(&self, device_id: &str, ttl_secs: u64) -> Option<String> {
        let devices = self.devices.lock().unwrap();
        if !devices.contains_key(device_id) {
            return None;
        }
        drop(devices);

        // 生成 6 位数字配对码
        let code = format!("{:06}", derive_id(&format!("pair/{}", device_id))
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(6)
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0) % 1000000);

        let pairing_code = PairingCode {
            code: code.clone(),
            device_id: device_id.to_string(),
            issued_at: Instant::now(),
            ttl_secs,
        };

        self.pairing_codes.lock().unwrap().insert(code.clone(), pairing_code);

        // 更新设备状态
        self.devices.lock().unwrap()
            .entry(device_id.to_string())
            .and_modify(|d| { d.status = DeviceStatus::Pairing; });

        Some(code)
    }

    /// 确认配对（transfer 阶段）
    pub fn confirm_pairing(&self, code: &str) -> PairResult {
        let mut pairing_codes = self.pairing_codes.lock().unwrap();
        let pc = match pairing_codes.remove(code) {
            Some(p) => p,
            None => return PairResult::InvalidCode,
        };

        // 检查过期
        if Instant::now().duration_since(pc.issued_at) > Duration::from_secs(pc.ttl_secs) {
            return PairResult::InvalidCode;
        }

        let mut devices = self.devices.lock().unwrap();

        // 检查是否已配对
        if let Some(d) = devices.get(&pc.device_id) {
            if d.status == DeviceStatus::Paired {
                return PairResult::AlreadyPaired;
            }
        } else {
            return PairResult::UnknownDevice;
        }

        // 检查配对上限
        let paired_count = devices.values().filter(|d| d.status == DeviceStatus::Paired).count();
        if paired_count >= MAX_PAIRED_DEVICES {
            return PairResult::MaxDevicesReached;
        }

        // 完成配对
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        if let Some(d) = devices.get_mut(&pc.device_id) {
            d.status = DeviceStatus::Paired;
            d.paired_at = Some(now);
        }

        PairResult::Paired
    }

    /// 解除配对（close 阶段）
    pub fn unpair(&self, device_id: &str) -> bool {
        let mut devices = self.devices.lock().unwrap();
        if let Some(d) = devices.get_mut(device_id) {
            d.status = DeviceStatus::Offline;
            d.paired_at = None;
            return true;
        }
        false
    }

    /// 列出所有设备
    pub fn all_devices(&self) -> Vec<DeviceInfo> {
        self.devices.lock().unwrap().values().cloned().collect()
    }

    /// 仅列出已配对设备
    pub fn paired_devices(&self) -> Vec<DeviceInfo> {
        self.devices.lock().unwrap()
            .values()
            .filter(|d| d.status == DeviceStatus::Paired)
            .cloned()
            .collect()
    }

    /// 获取设备详情
    pub fn get(&self, device_id: &str) -> Option<DeviceInfo> {
        self.devices.lock().unwrap().get(device_id).cloned()
    }

    /// 更新设备最后活跃时间
    pub fn heartbeat(&self, device_id: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.devices.lock().unwrap()
            .entry(device_id.to_string())
            .and_modify(|d| { d.last_seen = now; });
    }

    /// 标记超时设备为离线
    pub fn mark_offline(&self, timeout_secs: u64) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        self.devices.lock().unwrap().values_mut().for_each(|d| {
            if now.saturating_sub(d.last_seen) > timeout_secs && d.status == DeviceStatus::Paired {
                d.status = DeviceStatus::Offline;
            }
        });
    }

    /// 清理过期的配对码
    pub fn cleanup_codes(&self) {
        let now = Instant::now();
        self.pairing_codes.lock().unwrap()
            .retain(|_, pc| now.duration_since(pc.issued_at) <= Duration::from_secs(pc.ttl_secs));
    }

    /// 设备统计
    pub fn stats(&self) -> serde_json::Value {
        let devices = self.devices.lock().unwrap();
        let paired = devices.values().filter(|d| d.status == DeviceStatus::Paired).count();
        let discovered = devices.values().filter(|d| d.status == DeviceStatus::Discovered).count();
        let offline = devices.values().filter(|d| d.status == DeviceStatus::Offline).count();
        serde_json::json!({
            "total": devices.len(),
            "paired": paired,
            "discovered": discovered,
            "offline": offline,
            "max_paired": MAX_PAIRED_DEVICES,
        })
    }
}

impl Default for DeviceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_and_pair() {
        let reg = DeviceRegistry::new();
        reg.discover("phone-001", "My Phone", DeviceType::Phone, "192.168.1.100");

        let code = reg.issue_pairing_code("phone-001", 60);
        assert!(code.is_some());

        let result = reg.confirm_pairing(&code.unwrap());
        assert_eq!(result, PairResult::Paired);

        let device = reg.get("phone-001").unwrap();
        assert_eq!(device.status, DeviceStatus::Paired);
    }

    #[test]
    fn invalid_code_rejected() {
        let reg = DeviceRegistry::new();
        assert_eq!(reg.confirm_pairing("000000"), PairResult::InvalidCode);
    }

    #[test]
    fn unpair_sets_offline() {
        let reg = DeviceRegistry::new();
        reg.discover("phone-001", "Phone", DeviceType::Phone, "192.168.1.100");
        let code = reg.issue_pairing_code("phone-001", 60).unwrap();
        reg.confirm_pairing(&code);

        assert!(reg.unpair("phone-001"));
        let device = reg.get("phone-001").unwrap();
        assert_eq!(device.status, DeviceStatus::Offline);
    }

    #[test]
    fn paired_devices_filtered() {
        let reg = DeviceRegistry::new();
        reg.discover("d1", "Device 1", DeviceType::Phone, "10.0.0.1");
        reg.discover("d2", "Device 2", DeviceType::Tablet, "10.0.0.2");

        let code = reg.issue_pairing_code("d1", 60).unwrap();
        reg.confirm_pairing(&code);

        assert_eq!(reg.paired_devices().len(), 1);
        assert_eq!(reg.all_devices().len(), 2);
    }
}
