//! 退出码分类 — 30+ 条退出码，对齐 systemd/LSB 规范
//!
//! 每个退出码对应一类故障，便于运维诊断和自动化脚本判断。
//!
//! 署名: GLM

/// 退出码分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExitCategory {
    /// 成功退出
    Success,
    /// 通用错误
    Generic,
    /// 配置错误
    Config,
    /// 内核模块故障
    Core,
    /// API 服务器故障
    Api,
    /// 插件故障
    Plugin,
    /// 边缘区故障
    Edge,
    /// 权限系统故障
    Permission,
    /// 凭证安全故障
    Credential,
    /// 内存故障
    Memory,
    /// IO 故障
    Io,
    /// 信号
    Signal,
    /// 未分类崩溃
    Unknown,
}

impl ExitCategory {
    pub fn code(&self) -> &'static str {
        match self {
            ExitCategory::Success => "success",
            ExitCategory::Generic => "generic",
            ExitCategory::Config => "config",
            ExitCategory::Core => "core",
            ExitCategory::Api => "api",
            ExitCategory::Plugin => "plugin",
            ExitCategory::Edge => "edge",
            ExitCategory::Permission => "permission",
            ExitCategory::Credential => "credential",
            ExitCategory::Memory => "memory",
            ExitCategory::Io => "io",
            ExitCategory::Signal => "signal",
            ExitCategory::Unknown => "unknown",
        }
    }

    pub fn all() -> Vec<ExitCategory> {
        vec![
            ExitCategory::Success,
            ExitCategory::Generic,
            ExitCategory::Config,
            ExitCategory::Core,
            ExitCategory::Api,
            ExitCategory::Plugin,
            ExitCategory::Edge,
            ExitCategory::Permission,
            ExitCategory::Credential,
            ExitCategory::Memory,
            ExitCategory::Io,
            ExitCategory::Signal,
            ExitCategory::Unknown,
        ]
    }

    /// 是否为安全相关（凭证/权限）
    pub fn is_security(&self) -> bool {
        matches!(self, ExitCategory::Credential | ExitCategory::Permission)
    }

    /// 是否为可恢复（非 Fatal）
    pub fn is_recoverable(&self) -> bool {
        !matches!(
            self,
            ExitCategory::Credential | ExitCategory::Memory | ExitCategory::Core
        )
    }
}

/// 退出码定义
#[derive(Debug, Clone, Copy)]
pub struct ExitCode {
    /// 数字退出码
    pub code: i32,
    /// 分类
    pub category: ExitCategory,
    /// 人类可读名称
    pub name: &'static str,
    /// 描述
    pub description: &'static str,
    /// 是否安全相关
    pub security: bool,
}

/// 退出码表 — 完整定义
pub const EXIT_CODES: &[ExitCode] = &[
    // === Success ===
    ExitCode { code: 0, category: ExitCategory::Success, name: "OK", description: "正常退出", security: false },

    // === Generic ===
    ExitCode { code: 1, category: ExitCategory::Generic, name: "GENERIC_ERROR", description: "通用错误", security: false },
    ExitCode { code: 2, category: ExitCategory::Generic, name: "INVALID_USAGE", description: "命令行参数错误", security: false },

    // === Config ===
    ExitCode { code: 3, category: ExitCategory::Config, name: "CONFIG_MISSING", description: "配置文件缺失", security: false },
    ExitCode { code: 4, category: ExitCategory::Config, name: "CONFIG_INVALID", description: "配置格式无效", security: false },
    ExitCode { code: 5, category: ExitCategory::Config, name: "CONFIG_PERMISSION", description: "配置文件权限错误", security: false },

    // === Core ===
    ExitCode { code: 10, category: ExitCategory::Core, name: "CORE_ENVELOPE_ERROR", description: "信封系统错误", security: false },
    ExitCode { code: 11, category: ExitCategory::Core, name: "CORE_DISPATCH_ERROR", description: "调度器错误", security: false },
    ExitCode { code: 12, category: ExitCategory::Core, name: "CORE_PANIC", description: "内核不可恢复 panic", security: false },
    ExitCode { code: 13, category: ExitCategory::Core, name: "CORE_LAN_CHANNEL", description: "LAN 通道错误", security: false },

    // === API ===
    ExitCode { code: 20, category: ExitCategory::Api, name: "API_BIND_FAILED", description: "API 端口绑定失败", security: false },
    ExitCode { code: 21, category: ExitCategory::Api, name: "API_HANDLER_PANIC", description: "API 处理器 panic", security: false },
    ExitCode { code: 22, category: ExitCategory::Api, name: "API_ROUTER_ERROR", description: "路由器错误", security: false },
    ExitCode { code: 23, category: ExitCategory::Api, name: "API_AUTH_FAILURE", description: "认证系统故障", security: true },

    // === Plugin ===
    ExitCode { code: 30, category: ExitCategory::Plugin, name: "PLUGIN_LOAD_FAILED", description: "插件加载失败", security: false },
    ExitCode { code: 31, category: ExitCategory::Plugin, name: "PLUGIN_RUNTIME_PANIC", description: "插件运行时 panic", security: false },
    ExitCode { code: 32, category: ExitCategory::Plugin, name: "PLUGIN_ABI_MISMATCH", description: "插件 ABI 版本不匹配", security: false },

    // === Edge ===
    ExitCode { code: 40, category: ExitCategory::Edge, name: "EDGE_GATEWAY_ERROR", description: "边缘网关故障", security: false },
    ExitCode { code: 41, category: ExitCategory::Edge, name: "EDGE_SYNC_ERROR", description: "跨设备同步错误", security: false },
    ExitCode { code: 42, category: ExitCategory::Edge, name: "EDGE_PAIRING_ERROR", description: "设备配对错误", security: false },

    // === Permission ===
    ExitCode { code: 50, category: ExitCategory::Permission, name: "PERM_SYSTEM_ERROR", description: "权限系统故障", security: true },
    ExitCode { code: 51, category: ExitCategory::Permission, name: "PERM_VIOLATION", description: "权限违规（安全）", security: true },
    ExitCode { code: 52, category: ExitCategory::Permission, name: "PERM_CATALOG_CORRUPT", description: "权限目录损坏", security: true },

    // === Credential ===
    ExitCode { code: 60, category: ExitCategory::Credential, name: "VAULT_COMPROMISED", description: "凭证金库被篡改", security: true },
    ExitCode { code: 61, category: ExitCategory::Credential, name: "CREDENTIAL_LEAK_DETECTED", description: "检测到凭证泄露", security: true },
    ExitCode { code: 62, category: ExitCategory::Credential, name: "VAULT_INIT_FAILED", description: "凭证金库初始化失败", security: true },
    ExitCode { code: 63, category: ExitCategory::Credential, name: "TOKEN_STORE_CORRUPT", description: "Token 存储损坏", security: true },

    // === Memory ===
    ExitCode { code: 70, category: ExitCategory::Memory, name: "OOM", description: "内存不足", security: false },
    ExitCode { code: 71, category: ExitCategory::Memory, name: "STACK_OVERFLOW", description: "栈溢出", security: false },
    ExitCode { code: 72, category: ExitCategory::Memory, name: "MEMORY_CORRUPTION", description: "内存损坏", security: false },

    // === IO ===
    ExitCode { code: 80, category: ExitCategory::Io, name: "FS_ERROR", description: "文件系统错误", security: false },
    ExitCode { code: 81, category: ExitCategory::Io, name: "NETWORK_ERROR", description: "网络错误", security: false },
    ExitCode { code: 82, category: ExitCategory::Io, name: "DISK_FULL", description: "磁盘空间不足", security: false },

    // === Signal ===
    ExitCode { code: 90, category: ExitCategory::Signal, name: "SIGTERM", description: "收到 SIGTERM 信号", security: false },
    ExitCode { code: 91, category: ExitCategory::Signal, name: "SIGINT", description: "收到 SIGINT (Ctrl+C)", security: false },
    ExitCode { code: 92, category: ExitCategory::Signal, name: "SIGHUP", description: "收到 SIGHUP 信号", security: false },

    // === Unknown ===
    ExitCode { code: 99, category: ExitCategory::Unknown, name: "UNCLASSIFIED", description: "未分类崩溃", security: false },
    ExitCode { code: 100, category: ExitCategory::Unknown, name: "CATCH_ALL", description: "兜底捕获（未知错误）", security: false },
];

/// 查询函数
pub fn count() -> usize {
    EXIT_CODES.len()
}

pub fn find(code: i32) -> Option<&'static ExitCode> {
    EXIT_CODES.iter().find(|e| e.code == code)
}

pub fn by_category(cat: ExitCategory) -> Vec<&'static ExitCode> {
    EXIT_CODES.iter().filter(|e| e.category == cat).collect()
}

pub fn security_codes() -> Vec<&'static ExitCode> {
    EXIT_CODES.iter().filter(|e| e.security).collect()
}

/// 根据 panic 消息推断退出码
pub fn from_panic_message(msg: &str) -> ExitCode {
    let lower = msg.to_lowercase();

    // 凭证泄露
    if lower.contains("token") || lower.contains("credential") || lower.contains("secret") || lower.contains("password") {
        return *find(61).unwrap();
    }
    // 内存
    if lower.contains("oom") || lower.contains("out of memory") || lower.contains("alloc") {
        return *find(70).unwrap();
    }
    if lower.contains("stack overflow") || lower.contains("recursion") {
        return *find(71).unwrap();
    }
    // 栈/内存损坏
    if lower.contains("corruption") || lower.contains("corrupted") || lower.contains("poison") {
        return *find(72).unwrap();
    }
    // 核心
    if lower.contains("envelope") || lower.contains("dispatch") {
        return *find(10).unwrap();
    }
    if lower.contains("lan_channel") || lower.contains("channel") {
        return *find(13).unwrap();
    }
    // API
    if lower.contains("bind") || lower.contains("listen") || lower.contains("port") {
        return *find(20).unwrap();
    }
    if lower.contains("router") || lower.contains("route") {
        return *find(22).unwrap();
    }
    // 插件
    if lower.contains("plugin") {
        if lower.contains("load") { return *find(30).unwrap(); }
        if lower.contains("abi") { return *find(32).unwrap(); }
        return *find(31).unwrap();
    }
    // 边缘
    if lower.contains("edge") || lower.contains("gateway") {
        return *find(40).unwrap();
    }
    // 权限
    if lower.contains("permission") || lower.contains("denied") {
        return *find(51).unwrap();
    }
    // IO
    if lower.contains("io") || lower.contains("file") || lower.contains("fs") {
        return *find(80).unwrap();
    }
    if lower.contains("network") || lower.contains("socket") || lower.contains("connect") {
        return *find(81).unwrap();
    }
    // 索引越界 — 通常是内存类
    if lower.contains("index out of bounds") || lower.contains("slice") {
        return *find(72).unwrap();
    }
    // unwrap / Option
    if lower.contains("unwrap") || lower.contains("called option") || lower.contains("none") {
        return *find(12).unwrap();
    }

    *find(99).unwrap()
}

/// 校验退出码表完整性
pub fn validate() -> Result<(), String> {
    let mut codes = std::collections::BTreeSet::new();
    for e in EXIT_CODES {
        if !codes.insert(e.code) {
            return Err(format!("duplicate_exit_code:{}", e.code));
        }
    }
    if EXIT_CODES.len() < 30 {
        return Err("exit_codes_too_small".to_string());
    }
    // 验证 0 存在
    if find(0).is_none() {
        return Err("missing_success_code".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_have_30_plus() {
        assert!(count() >= 30, "count={}", count());
        assert_eq!(validate(), Ok(()));
    }

    #[test]
    fn success_code_is_zero() {
        let ok = find(0).unwrap();
        assert_eq!(ok.category, ExitCategory::Success);
        assert!(!ok.security);
    }

    #[test]
    fn security_codes_exist() {
        let sec = security_codes();
        assert!(!sec.is_empty());
        assert!(sec.iter().all(|c| c.security));
    }

    #[test]
    fn from_panic_message_detects_credential() {
        let code = from_panic_message("token leak in Bearer xyz");
        assert_eq!(code.code, 61);
        assert!(code.security);
    }

    #[test]
    fn from_panic_message_detects_memory() {
        let code = from_panic_message("out of memory allocation");
        assert_eq!(code.code, 70);
    }

    #[test]
    fn from_panic_message_detects_plugin() {
        let code = from_panic_message("plugin load failed: bad abi");
        assert_eq!(code.category, ExitCategory::Plugin);
    }

    #[test]
    fn from_panic_message_detects_unknown() {
        let code = from_panic_message("something weird happened");
        assert_eq!(code.code, 99);
    }

    #[test]
    fn all_categories_have_codes() {
        for cat in ExitCategory::all() {
            assert!(!by_category(cat).is_empty(), "category={:?} empty", cat);
        }
    }
}
