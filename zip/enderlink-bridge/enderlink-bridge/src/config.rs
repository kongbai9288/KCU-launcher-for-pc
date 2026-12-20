//! EOS 凭据配置、自检与 Epic 后台导出文本导入。
//!
//! 读取优先级：环境变量 > `eos.properties` 文件 > 缺失。
//!
//! 环境变量：`EOS_PRODUCT_ID`、`EOS_SANDBOX_ID`、`EOS_DEPLOYMENT_ID`、
//! `EOS_CLIENT_ID`、`EOS_CLIENT_SECRET`（`ENDERLINK_` 前缀同样兼容）。
//! 文件路径可用 `BRIDGE_CONFIG` 指定，默认依次查找当前目录、可执行文件所在目录。
//!
//! 当前进度：已从 Epic 后台导出文本拿到 Product ID / Live 沙盒 ID / Live 部署 ID；
//! 后台「客户端」一栏仍显示「尚无客户端」，因此 `client_id` / `client_secret` 缺失，
//! 真实 EOS 后端还不能启用。用 `enderlink-bridge --check-config` 随时查看还差什么。

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Epic Online Services 接入凭据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EosConfig {
    pub product_id: String,
    pub sandbox_id: String,
    pub deployment_id: String,
    pub client_id: String,
    pub client_secret: String,
}

/// 凭据加载结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadStatus {
    /// 五项齐全，可以初始化真实 EOS SDK。
    Ready(EosConfig),
    /// 缺少的字段名（环境变量名，人类可读），此时应回退 Mock。
    Missing(Vec<&'static str>),
}

/// 五个凭据字段：`(properties 键, 环境变量名)`。
pub const CREDENTIAL_FIELDS: [(&str, &str); 5] = [
    ("product_id", "EOS_PRODUCT_ID"),
    ("sandbox_id", "EOS_SANDBOX_ID"),
    ("deployment_id", "EOS_DEPLOYMENT_ID"),
    ("client_id", "EOS_CLIENT_ID"),
    ("client_secret", "EOS_CLIENT_SECRET"),
];

impl EosConfig {
    /// 从环境变量 + properties 文件加载凭据。
    pub fn load() -> LoadStatus {
        let (_, mut values) = collect_values();
        let mut missing: Vec<&'static str> = Vec::new();
        for (key, var) in CREDENTIAL_FIELDS {
            if !values.contains_key(key) {
                missing.push(var);
            }
        }
        if !missing.is_empty() {
            return LoadStatus::Missing(missing);
        }

        LoadStatus::Ready(EosConfig {
            product_id: values.remove("product_id").unwrap(),
            sandbox_id: values.remove("sandbox_id").unwrap(),
            deployment_id: values.remove("deployment_id").unwrap(),
            client_id: values.remove("client_id").unwrap(),
            client_secret: values.remove("client_secret").unwrap(),
        })
    }

    /// 供启动器在运行时注入凭据（不必落盘）。
    pub fn from_parts(
        product_id: impl Into<String>,
        sandbox_id: impl Into<String>,
        deployment_id: impl Into<String>,
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
    ) -> EosConfig {
        EosConfig {
            product_id: product_id.into(),
            sandbox_id: sandbox_id.into(),
            deployment_id: deployment_id.into(),
            client_id: client_id.into(),
            client_secret: client_secret.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// 凭据自检
// ---------------------------------------------------------------------------

/// 单个字段的自检状态。`preview` 只给非密钥字段，且做过脱敏。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldStatus {
    pub key: &'static str,
    pub env_var: &'static str,
    pub present: bool,
    pub preview: Option<String>,
}

/// 一次完整的自检报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigReport {
    pub fields: Vec<FieldStatus>,
    pub config_path: Option<PathBuf>,
    pub sdk_header: Option<PathBuf>,
    pub eos_feature: bool,
}

impl ConfigReport {
    /// 缺失字段的 properties 键。
    pub fn missing(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| !f.present)
            .map(|f| f.key)
            .collect()
    }

    pub fn ready(&self) -> bool {
        self.missing().is_empty()
    }
}

/// 读取当前生效配置并生成自检报告（不会打印任何密钥）。
pub fn inspect() -> ConfigReport {
    let (config_path, values) = collect_values();
    ConfigReport {
        fields: status_from(&values),
        config_path,
        sdk_header: find_sdk_header(),
        eos_feature: cfg!(feature = "eos"),
    }
}

fn status_from(values: &BTreeMap<&'static str, String>) -> Vec<FieldStatus> {
    let mut fields = Vec::new();
    for (key, var) in CREDENTIAL_FIELDS {
        let value = values.get(key);
        let present = value.map(|s| !s.trim().is_empty()).unwrap_or(false);
        let preview = match (present, key) {
            (true, "client_secret") => Some("(已设置，不显示)".to_string()),
            (true, _) => value.map(|s| mask(s)),
            (false, _) => None,
        };
        fields.push(FieldStatus {
            key,
            env_var: var,
            present,
            preview,
        });
    }
    fields
}

/// 首尾保留、中间省略，避免日志里出现完整 ID。
fn mask(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 12 {
        return "*".repeat(chars.len().min(8));
    }
    let head: String = chars[..8].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

/// 探测本机 EOS SDK：优先 `EOS_SDK_DIR`，其次可执行文件旁的 Shipping 动态库，
/// 最后兼容旧约定 `third_party/eos/SDK/Include/EOSSDK.h`。
fn find_sdk_header() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("EOS_SDK_DIR") {
        let root = PathBuf::from(dir);
        for rel in [
            "Include/EOSSDK.h",
            "Bin/libEOSSDK-Linux-Shipping.so",
            "Bin/EOSSDK-Win64-Shipping.dll",
        ] {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let mut roots = vec![PathBuf::from(".")];
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    for root in &roots {
        for name in [
            "libEOSSDK-Linux-Shipping.so",
            "EOSSDK-Win64-Shipping.dll",
            "libEOSSDK-Mac-Shipping.dylib",
        ] {
            let candidate = root.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let candidate = root.join("third_party/eos/SDK/Include/EOSSDK.h");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// 收集当前生效的五项值：先文件，再用环境变量覆盖。
fn collect_values() -> (Option<PathBuf>, BTreeMap<&'static str, String>) {
    let mut values: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut config_path = None;

    if let Some((path, map)) = locate_properties_file() {
        config_path = Some(path);
        for (key, _) in CREDENTIAL_FIELDS {
            let camel = to_camel(key);
            if let Some(v) = map.get(key).or_else(|| map.get(camel.as_str())) {
                if !v.trim().is_empty() {
                    values.insert(key, v.trim().to_string());
                }
            }
        }
    }

    for (key, var) in CREDENTIAL_FIELDS {
        if let Some(v) = env_var(var) {
            if !v.trim().is_empty() {
                values.insert(key, v.trim().to_string());
            }
        }
    }

    (config_path, values)
}

fn env_var(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .or_else(|| env::var(name.replacen("EOS_", "ENDERLINK_", 1)).ok())
}

fn to_camel(snake: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in snake.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// 查找并解析 properties 文件。
fn locate_properties_file() -> Option<(PathBuf, BTreeMap<String, String>)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path) = env::var_os("BRIDGE_CONFIG") {
        candidates.push(PathBuf::from(path));
    }
    candidates.push(PathBuf::from("eos.properties"));
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("eos.properties"));
        }
    }

    for path in candidates {
        if let Ok(text) = fs::read_to_string(&path) {
            return Some((path, parse_properties(&text)));
        }
    }
    None
}

fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    map
}

// ---------------------------------------------------------------------------
// Epic 后台导出文本导入
// ---------------------------------------------------------------------------

/// 从 Epic 开发者后台页面复制出来的文本里解析出的凭据。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EpicExport {
    pub product_name: Option<String>,
    /// 已识别的字段值（properties 键 → 值）。
    pub values: BTreeMap<&'static str, String>,
    /// 后台明确写着「尚无客户端」。
    pub client_missing: bool,
    pub live_sandbox: bool,
    pub live_deployment: bool,
    /// 页面里出现了 Peer2Peer 策略模板（匿名设备登录需要它）。
    pub has_peer2peer_policy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Product,
    Client,
    Sandbox,
    Deployment,
}

/// 解析 Epic 后台导出文本。
///
/// 兼容三种来源：
/// - 门户「产品设置」页面复制的表格文本（中文表头 + 32 位十六进制 ID，如 `kcu.txt`）；
/// - `SDK Download & Credentials` 提供的 `SampleConstants.h` 片段
///   （`static constexpr char ClientCredentialsId[] = "..."`）；
/// - 形如 `Product ID: xxx` / `client_id=xxx` 的键值文本。
///
/// **显式键值优先于 32 位十六进制 ID 的启发式推断**，否则 SDK 片段里的 ProductId
/// 会在「客户端策略」段落里被误认成 Client ID。
/// 解析结果只做「填空」：不会覆盖配置文件里已有的非空值。
pub fn parse_epic_export(text: &str) -> EpicExport {
    let mut out = EpicExport::default();
    let mut section = Section::Product;
    // 先收集启发式识别的 32 位 ID，等显式键值全部处理完再「填空」。
    let mut hex_candidates: Vec<(Section, String)> = Vec::new();

    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }

        if line.contains("Peer2Peer") || line.contains("Peer2peer") {
            out.has_peer2peer_policy = true;
        }
        if line.contains("尚无客户端") {
            out.client_missing = true;
            section = Section::Client;
            continue;
        }
        if line.contains("客户端") {
            section = Section::Client;
        } else if line.contains("部署") {
            section = Section::Deployment;
        } else if line.contains("沙盒") {
            section = Section::Sandbox;
        }

        if line.contains("Live") {
            match section {
                Section::Sandbox => out.live_sandbox = true,
                Section::Deployment => out.live_deployment = true,
                _ => {}
            }
        }

        // 第一行通常是产品名 / 客户端名（后台导出常带一个尾部制表符）。
        if index == 0 && out.product_name.is_none() {
            if let Some(word) = line.split_whitespace().next() {
                if !word.is_empty() && !is_hex32(word) && word.is_ascii() {
                    out.product_name = Some(word.to_string());
                }
            }
        }

        // 显式键值优先：SDK 示例头文件，其次普通 key=value。
        if let Some((field, value)) = parse_sample_constant(line) {
            out.values.entry(field).or_insert(value);
        } else if let Some((key, value)) = split_kv(line) {
            if let Some(field) = normalize_key(key) {
                if !value.is_empty() {
                    out.values.entry(field).or_insert(value);
                }
            }
        }

        // 页面表格里的 32 位十六进制 ID（延后处理）。
        for id in hex32_tokens(line) {
            hex_candidates.push((section, id));
        }
    }

    for (section, id) in hex_candidates {
        let field = match section {
            Section::Deployment => "deployment_id",
            Section::Sandbox => "sandbox_id",
            Section::Client => "client_id",
            Section::Product => "product_id",
        };
        out.values.entry(field).or_insert(id);
    }

    out
}

/// 解析 EOS SDK 示例头文件的一行，例如：
/// `static constexpr char ClientCredentialsId[] = "xyza...";`
fn parse_sample_constant(line: &str) -> Option<(&'static str, String)> {
    let bracket = line.find("[]")?;
    let key: String = line[..bracket]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    let first_quote = line.find('"')?;
    let rest = &line[first_quote + 1..];
    let end_quote = rest.find('"')?;
    let value = &rest[..end_quote];
    if value.is_empty() {
        return None;
    }
    let field = match key.to_lowercase().as_str() {
        "productid" => "product_id",
        "sandboxid" => "sandbox_id",
        "deploymentid" => "deployment_id",
        "clientcredentialsid" | "clientid" => "client_id",
        "clientcredentialssecret" | "clientsecret" => "client_secret",
        _ => return None,
    };
    Some((field, value.to_string()))
}

/// 一次导入的结果摘要（不含任何密钥值）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub path: PathBuf,
    pub product_name: Option<String>,
    /// 本次新写入的字段。
    pub written: Vec<&'static str>,
    /// 配置文件里已有值、被保留未覆盖的字段。
    pub kept: Vec<&'static str>,
    /// 导入后仍然缺失的字段。
    pub missing: Vec<&'static str>,
    pub client_missing: bool,
    pub live_sandbox: bool,
    pub live_deployment: bool,
    pub has_peer2peer_policy: bool,
}

/// 解析后台导出文本，把识别到的值合并写入 properties 文件（不覆盖已有非空值）。
pub fn import_epic_export(text: &str, path: &Path) -> io::Result<ImportReport> {
    let export = parse_epic_export(text);
    let mut existing = fs::read_to_string(path)
        .map(|s| parse_properties(&s))
        .unwrap_or_default();

    let mut written = Vec::new();
    let mut kept = Vec::new();
    for (key, _) in CREDENTIAL_FIELDS {
        if let Some(value) = export.values.get(key) {
            if has_value(&existing, key) {
                kept.push(key);
            } else {
                existing.insert(key.to_string(), value.clone());
                written.push(key);
            }
        }
    }

    write_properties(path, &existing)?;

    let mut missing = Vec::new();
    for (key, _) in CREDENTIAL_FIELDS {
        if !has_value(&existing, key) {
            missing.push(key);
        }
    }

    Ok(ImportReport {
        path: path.to_path_buf(),
        product_name: export.product_name,
        written,
        kept,
        missing,
        client_missing: export.client_missing,
        live_sandbox: export.live_sandbox,
        live_deployment: export.live_deployment,
        has_peer2peer_policy: export.has_peer2peer_policy,
    })
}

fn has_value(map: &BTreeMap<String, String>, key: &str) -> bool {
    let camel = to_camel(key);
    map.get(key)
        .or_else(|| map.get(camel.as_str()))
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

/// 写出 properties 文件：先写临时文件再原子改名；Unix 下设为 0600（含密钥）。
pub fn write_properties(path: &Path, map: &BTreeMap<String, String>) -> io::Result<()> {
    let mut out = String::from(
        "# Epic Online Services 凭据（EnderLink Bridge）\n\
         # 来源：Epic 开发者后台 → SDK Download & Credentials / 产品设置页面\n\
         # 必须使用 Live 沙盒与 Live 部署，客户端策略需开放 Connect(匿名设备登录)、Lobbies、P2P。\n\
         # 注意：填入 client_secret 后请自行保管，勿提交到公开仓库或随公开分发包发布；\n\
         #       本文件已被 .gitignore 忽略。用 --check-config 查看当前状态。\n",
    );
    for (key, _) in CREDENTIAL_FIELDS {
        let camel = to_camel(key);
        let value = map
            .get(key)
            .or_else(|| map.get(camel.as_str()))
            .cloned()
            .unwrap_or_default();
        out.push_str(&format!("{key}={value}\n"));
    }
    for (key, value) in map {
        if !is_known_key(key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    fs::write(&tmp, out)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&tmp, path)
}

fn is_known_key(key: &str) -> bool {
    CREDENTIAL_FIELDS.iter().any(|(k, _)| *k == key || to_camel(k) == key)
}

fn split_kv(line: &str) -> Option<(&str, String)> {
    for sep in ['=', ':', '：'] {
        if let Some((key, value)) = line.split_once(sep) {
            return Some((key, value.trim().to_string()));
        }
    }
    None
}

fn normalize_key(key: &str) -> Option<&'static str> {
    let normalized = key.trim().to_lowercase().replace([' ', '_', '-'], "");
    match normalized.as_str() {
        "productid" | "产品id" => Some("product_id"),
        "sandboxid" | "沙盒id" => Some("sandbox_id"),
        "deploymentid" | "部署id" => Some("deployment_id"),
        "clientid" | "客户端id" => Some("client_id"),
        "clientsecret" | "客户端密钥" => Some("client_secret"),
        _ => None,
    }
}

fn is_hex32(token: &str) -> bool {
    token.len() == 32 && token.chars().all(|c| c.is_ascii_hexdigit())
}

/// 取出行里所有恰好 32 位的十六进制串（Epic 的各类 ID 都是这个形状）。
fn hex32_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in line.chars() {
        if c.is_ascii_hexdigit() {
            current.push(c);
        } else {
            if is_hex32(&current) {
                out.push(current.clone());
            }
            current.clear();
        }
    }
    if is_hex32(&current) {
        out.push(current);
    }
    out
}

// ---------------------------------------------------------------------------
// 模板
// ---------------------------------------------------------------------------

/// 生成一份带注释的空配置模板（供 `--init-config` 使用）。
pub fn example_properties() -> &'static str {
    r#"# Epic Online Services 凭据
# 从 https://dev.epicgames.com/portal 获取；必须使用 Live 沙盒与 Live 部署，
# 客户端策略需开放 Connect(匿名设备登录)、Lobbies、P2P。
# 也可以用 --import-credentials <后台导出文本> 自动填入已识别的 ID。
# 五项齐备后，以 cargo build --release --features eos 编译即可启用真实 EOS 后端。
product_id=
sandbox_id=
deployment_id=
client_id=
client_secret=
"#
}

/// 把模板写到指定路径。
pub fn write_example(path: &Path) -> io::Result<()> {
    fs::write(path, example_properties())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Epic 后台「kcu」产品页面的真实导出文本（2026-12-03 创建部署）。
    const KCU_EXPORT: &str = "kcu\t\n\
<redacted-32hex-01>\n\n\
客户端\n\
客户端策略类型\t客户端 ID\t客户端密钥\n\
尚无客户端。\n\
在客户端部分创建新客户端。\n\n\
沙盒\n\
沙盒类别\t沙盒 ID\n\
Live\t\n\
<redacted-32hex-02>\n\n\
部署\n\
部署名称\t沙盒\t部署 ID\n\
Live Deployment\tLive\t\n\
<redacted-32hex-03>\n\n\
Live 沙盒部署\n\n\
1 个部署\n\
部署名称与 ID\t类型\t状态\t已关联\n\
Live Deployment\n\n\
<redacted-32hex-04>\n\
<redacted-32hex-05>\n\n\
已创建\n\
2026年12月3日 13:28\n";

    #[test]
    fn parses_properties() {
        let map = parse_properties(" # comment\nproduct_id = abc \nclientId=xyz\n");
        assert_eq!(map.get("product_id").unwrap(), "abc");
        assert_eq!(map.get("clientId").unwrap(), "xyz");
    }

    #[test]
    fn camel_case() {
        assert_eq!(to_camel("client_secret"), "clientSecret");
        assert_eq!(to_camel("product_id"), "productId");
    }

    #[test]
    fn parses_epic_portal_export() {
        let export = parse_epic_export(KCU_EXPORT);
        assert_eq!(export.product_name.as_deref(), Some("kcu"));
        assert_eq!(
            export.values.get("product_id").map(String::as_str),
            Some("<redacted-32hex-06>")
        );
        assert_eq!(
            export.values.get("sandbox_id").map(String::as_str),
            Some("<redacted-32hex-07>")
        );
        assert_eq!(
            export.values.get("deployment_id").map(String::as_str),
            Some("<redacted-32hex-08>")
        );
        assert!(export.values.get("client_id").is_none());
        assert!(export.values.get("client_secret").is_none());
        assert!(export.client_missing, "后台明确写着尚无客户端");
        assert!(export.live_sandbox);
        assert!(export.live_deployment);
    }

    #[test]
    fn parses_key_value_credentials() {
        let export = parse_epic_export(
            "Product ID: <redacted-32hex-09>\n\
             Sandbox ID: <redacted-32hex-10>\n\
             Deployment ID: <redacted-32hex-11>\n\
             client_id = xyza\nclient_secret: my-secret-value\n",
        );
        assert_eq!(export.values.get("product_id").unwrap(), "<redacted-32hex-12>");
        assert_eq!(export.values.get("sandbox_id").unwrap(), "<redacted-32hex-13>");
        assert_eq!(export.values.get("deployment_id").unwrap(), "<redacted-32hex-14>");
        assert_eq!(export.values.get("client_id").unwrap(), "xyza");
        assert_eq!(export.values.get("client_secret").unwrap(), "my-secret-value");
    }

    #[test]
    fn status_masks_ids_and_hides_secret() {
        let mut values: BTreeMap<&'static str, String> = BTreeMap::new();
        values.insert("product_id", "<redacted-32hex-15>".into());
        values.insert("client_secret", "super-secret".into());
        let fields = status_from(&values);
        let product = fields.iter().find(|f| f.key == "product_id").unwrap();
        assert!(product.present);
        assert_eq!(product.preview.as_deref(), Some("<redacted-id>"));
        let secret = fields.iter().find(|f| f.key == "client_secret").unwrap();
        assert_eq!(secret.preview.as_deref(), Some("(已设置，不显示)"));
        assert_eq!(fields.iter().filter(|f| !f.present).count(), 3);
    }

    /// 创建客户端后后台给出的 SDK 凭据片段，值全部替换为测试占位符（不含真实密钥）。
    const SDK_EXPORT: &str = r#"kcu launcher

xyzaTESTCLIENTID0000000000000000

kcu plus自定义

Lobbies, Notifications, Sanctions, Sessions, Stats, Title Storage

客户端策略

kcu p2pPeer2Peer

Achievements, Leaderboards, Lobbies, Metrics, Notifications, Voice
#pragma once
struct SampleConstants
{
    static constexpr char ProductId[] = "<redacted-32hex-16>";
    static constexpr char ApplicationId[] = "";
    static constexpr char SandboxId[] = "<redacted-32hex-17>";
    static constexpr char DeploymentId[] = "<redacted-32hex-18>";
    static constexpr char ClientCredentialsId[] = "TESTCLIENTID0000000000000000000";
    static constexpr char ClientCredentialsSecret[] = "test-secret-not-a-real-one";
    static constexpr char EncryptionKey[] = "1111111111111111111111111111111111111111111111111111111";
};
"#;

    #[test]
    fn parses_sdk_sample_constants() {
        let export = parse_epic_export(SDK_EXPORT);
        assert_eq!(export.product_name.as_deref(), Some("kcu"));
        assert!(!export.client_missing);
        assert!(export.has_peer2peer_policy);
        assert_eq!(
            export.values.get("product_id").map(String::as_str),
            Some("<redacted-32hex-19>")
        );
        assert_eq!(
            export.values.get("sandbox_id").map(String::as_str),
            Some("<redacted-32hex-20>")
        );
        assert_eq!(
            export.values.get("deployment_id").map(String::as_str),
            Some("<redacted-32hex-21>")
        );
        // 显式键值必须优先：ProductId 的 hex 不能被误当成 Client ID。
        assert_eq!(
            export.values.get("client_id").map(String::as_str),
            Some("TESTCLIENTID0000000000000000000")
        );
        assert_eq!(
            export.values.get("client_secret").map(String::as_str),
            Some("test-secret-not-a-real-one")
        );
    }

    #[test]
    fn import_sdk_export_fills_all_five() {
        let dir = env::temp_dir().join(format!("enderlink-bridge-sdk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("eos.properties");
        let report = import_epic_export(SDK_EXPORT, &path).unwrap();
        assert_eq!(report.written.len(), 5);
        assert!(report.missing.is_empty());
        assert!(report.has_peer2peer_policy);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("client_secret=test-secret-not-a-real-one"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_fills_only_missing_fields() {
        let dir = env::temp_dir().join(format!("enderlink-bridge-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("eos.properties");

        let report = import_epic_export(KCU_EXPORT, &path).unwrap();
        assert_eq!(report.written, vec!["product_id", "sandbox_id", "deployment_id"]);
        assert_eq!(report.missing, vec!["client_id", "client_secret"]);
        assert!(report.client_missing);
        assert!(report.live_sandbox && report.live_deployment);

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("product_id=<redacted-32hex-22>"));
        assert!(text.contains("client_id=\n"));

        // 手动补上 client_id 后再次导入，不能被解析结果覆盖，也不能被清空。
        let mut map = parse_properties(&text);
        map.insert("client_id".into(), "manual-client".into());
        write_properties(&path, &map).unwrap();
        let second = import_epic_export(KCU_EXPORT, &path).unwrap();
        assert!(second.kept.contains(&"product_id"));
        assert_eq!(second.missing, vec!["client_secret"]);
        let text2 = fs::read_to_string(&path).unwrap();
        assert!(text2.contains("client_id=manual-client"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "含密钥的配置文件应为 0600");
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
