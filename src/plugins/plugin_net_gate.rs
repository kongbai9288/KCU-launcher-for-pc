//! 105: plugin process isolation and launcher-owned egress gateway.
//!
//! This is a *policy / protocol data layer only*. It models the topology
//! where every plugin runs in a separate process with all outbound network
//! denied, and every request is handed to the launcher-side firewall gateway
//! over a local IPC channel. The launcher is the sole egress point, performs
//! the real request, strips credentials, and sends the response back.
//!
//! It does NOT start a process, bind a socket, install a firewall rule, call
//! a system API, or perform any network IO. Real execution remains unstarted,
//! consistent with rounds 102-104.
//!
//! Shapes follow published process-isolation references: Chromium's browser
//! process owning all network access with request-id IPC, Electron sandboxed
//! renderers delegating via IPC, Arcade/Arcadia empty-context WASI plus host
//! proxy, per-process WFP outbound blocks, and MSAL system-browser + PKCE
//! loopback for Microsoft sign-in.

use crate::lightweight::kcu_login_lock::KCU_LOGIN_DIGEST_V1;
use crate::plugins::manifest::valid_reverse_domain_id;
use serde_json::{json, Value};

pub const KCU_NET_GATE_ID: &str = "plugin.net_gate";
pub const KCU_NET_REQUEST_ENVELOPE: &str = "kcu.plugin.net.request";
pub const KCU_NET_RESPONSE_ENVELOPE: &str = "kcu.plugin.net.response";
pub const KCU_NET_SOLE_EGRESS: &str = "launcher_core";
pub const KCU_NET_ORIGIN_LAUNCHER: &str = "launcher_core";
pub const KCU_NET_ORIGIN_PLUGIN: &str = "plugin_host";
pub const KCU_NET_MAX_REQUEST_BYTES: u32 = 1_048_576;
pub const KCU_NET_MAX_RESPONSE_BYTES: u32 = 8_388_608;
pub const KCU_NET_MAX_TARGET_BYTES: usize = 2048;
pub const KCU_NET_MAX_REQUEST_ID_BYTES: usize = 64;
pub const KCU_NET_RATE_PER_WINDOW: u32 = 120;
pub const KCU_NET_ALLOWED_METHODS: &[&str] = &["GET", "POST", "HEAD", "PUT", "PATCH", "DELETE"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuProcessRole {
    LauncherCore,
    PluginHost,
    FirewallGateway,
    SystemBrowser,
}

impl KcuProcessRole {
    pub fn code(&self) -> &'static str {
        match self {
            KcuProcessRole::LauncherCore => "launcher_core",
            KcuProcessRole::PluginHost => "plugin_host",
            KcuProcessRole::FirewallGateway => "firewall_gateway",
            KcuProcessRole::SystemBrowser => "system_browser",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuIpcKind {
    WindowsNamedPipe,
    UnixDomainSocket,
    StdioFramed,
}

impl KcuIpcKind {
    pub fn code(&self) -> &'static str {
        match self {
            KcuIpcKind::WindowsNamedPipe => "windows_named_pipe",
            KcuIpcKind::UnixDomainSocket => "unix_domain_socket",
            KcuIpcKind::StdioFramed => "stdio_framed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuUserDataScope {
    None,
    PublicProfile,
    SettingsMeta,
    SelectedFile,
    Credential,
}

impl KcuUserDataScope {
    pub fn code(&self) -> &'static str {
        match self {
            KcuUserDataScope::None => "none",
            KcuUserDataScope::PublicProfile => "public_profile",
            KcuUserDataScope::SettingsMeta => "settings_meta",
            KcuUserDataScope::SelectedFile => "selected_file",
            KcuUserDataScope::Credential => "credential",
        }
    }
    pub fn needs_consent(&self) -> bool {
        *self != KcuUserDataScope::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuNetIntent {
    Network,
    RenderLogin,
    EmbeddedWebView,
    ReplaceLoginPage,
    OpenSystemBrowser,
}

impl KcuNetIntent {
    pub fn code(&self) -> &'static str {
        match self {
            KcuNetIntent::Network => "network",
            KcuNetIntent::RenderLogin => "render_login",
            KcuNetIntent::EmbeddedWebView => "embedded_web_view",
            KcuNetIntent::ReplaceLoginPage => "replace_login_page",
            KcuNetIntent::OpenSystemBrowser => "open_system_browser",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KcuEgressPolicy {
    pub deny_all: bool,
    pub https_only: bool,
    pub host_allowlist: Vec<String>,
    pub max_request_bytes: u32,
    pub max_response_bytes: u32,
    pub timeout_ms: u32,
    pub rate_per_window: u32,
    pub owner_approved: bool,
    pub user_approved: bool,
}

impl Default for KcuEgressPolicy {
    fn default() -> Self {
        Self {
            deny_all: true,
            https_only: true,
            host_allowlist: Vec::new(),
            max_request_bytes: KCU_NET_MAX_REQUEST_BYTES,
            max_response_bytes: KCU_NET_MAX_RESPONSE_BYTES,
            timeout_ms: 30_000,
            rate_per_window: KCU_NET_RATE_PER_WINDOW,
            owner_approved: false,
            user_approved: false,
        }
    }
}

impl KcuEgressPolicy {
    pub fn host_allowed(&self, target: &str) -> bool {
        self.host_allowlist.iter().any(|h| target == h)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KcuNetRequest {
    pub plugin_id: String,
    pub request_id: String,
    pub origin_role: KcuProcessRole,
    pub method: String,
    pub target: String,
    pub body_bytes: u32,
    pub scope: KcuUserDataScope,
    pub intent: KcuNetIntent,
    pub declared_capability: String,
    pub user_consent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuNetDecision {
    Forwarded,
    PendingUserConsent,
    DeniedForgedOrigin,
    DeniedPhishingSurface,
    DeniedCredentialScope,
    DeniedUserConsentMissing,
    DeniedEgressBlocked,
    DeniedHostNotAllowed,
    DeniedInsecureScheme,
    DeniedOversize,
    DeniedCapabilityMissing,
    DeniedRateLimited,
}

impl KcuNetDecision {
    pub fn code(&self) -> &'static str {
        match self {
            KcuNetDecision::Forwarded => "forwarded",
            KcuNetDecision::PendingUserConsent => "pending_user_consent",
            KcuNetDecision::DeniedForgedOrigin => "denied_forged_origin",
            KcuNetDecision::DeniedPhishingSurface => "denied_phishing_surface",
            KcuNetDecision::DeniedCredentialScope => "denied_credential_scope",
            KcuNetDecision::DeniedUserConsentMissing => "denied_user_consent_missing",
            KcuNetDecision::DeniedEgressBlocked => "denied_egress_blocked",
            KcuNetDecision::DeniedHostNotAllowed => "denied_host_not_allowlisted",
            KcuNetDecision::DeniedInsecureScheme => "denied_insecure_scheme",
            KcuNetDecision::DeniedOversize => "denied_oversize",
            KcuNetDecision::DeniedCapabilityMissing => "denied_capability_missing",
            KcuNetDecision::DeniedRateLimited => "denied_rate_limited",
        }
    }
    pub fn allowed(&self) -> bool {
        *self == KcuNetDecision::Forwarded
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KcuNetResponse {
    pub origin: String,
    pub request_id: String,
    pub status_class: String,
    pub body_bytes: u32,
    pub stripped: bool,
    pub from_gateway: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuRequestError {
    BadJson,
    BadPluginId,
    BadRequestId,
    BadMethod,
    BadTarget,
    BadScope,
    BadIntent,
    BadOrigin,
    BadBody,
}

impl KcuRequestError {
    pub fn code(&self) -> &'static str {
        match self {
            KcuRequestError::BadJson => "bad_json",
            KcuRequestError::BadPluginId => "bad_plugin_id",
            KcuRequestError::BadRequestId => "bad_request_id",
            KcuRequestError::BadMethod => "bad_method",
            KcuRequestError::BadTarget => "bad_target",
            KcuRequestError::BadScope => "bad_scope",
            KcuRequestError::BadIntent => "bad_intent",
            KcuRequestError::BadOrigin => "bad_origin",
            KcuRequestError::BadBody => "bad_body",
        }
    }
}

#[derive(Debug, Clone)]
pub struct KcuRequestReject {
    pub code: KcuRequestError,
    pub field: String,
}

fn reject(code: KcuRequestError, field: &str) -> KcuRequestReject {
    KcuRequestReject { code, field: field.to_string() }
}

pub fn parse_net_request(raw: &str) -> Result<KcuNetRequest, KcuRequestReject> {
    let v: Value = serde_json::from_str(raw).map_err(|_| reject(KcuRequestError::BadJson, "$"))?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let plugin_id = s("plugin_id");
    if !valid_reverse_domain_id(&plugin_id) {
        return Err(reject(KcuRequestError::BadPluginId, "plugin_id"));
    }
    let request_id = s("request_id");
    if request_id.is_empty() || request_id.len() > KCU_NET_MAX_REQUEST_ID_BYTES {
        return Err(reject(KcuRequestError::BadRequestId, "request_id"));
    }
    let method = s("method");
    if !KCU_NET_ALLOWED_METHODS.contains(&method.as_str()) {
        return Err(reject(KcuRequestError::BadMethod, "method"));
    }
    let target = s("target");
    if target.is_empty() || target.len() > KCU_NET_MAX_TARGET_BYTES {
        return Err(reject(KcuRequestError::BadTarget, "target"));
    }
    let body_bytes = v.get("body_bytes").and_then(Value::as_u64).unwrap_or(0) as u32;
    if body_bytes > KCU_NET_MAX_REQUEST_BYTES {
        return Err(reject(KcuRequestError::BadBody, "body_bytes"));
    }
    let scope = match s("scope").as_str() {
        "none" => KcuUserDataScope::None,
        "public_profile" => KcuUserDataScope::PublicProfile,
        "settings_meta" => KcuUserDataScope::SettingsMeta,
        "selected_file" => KcuUserDataScope::SelectedFile,
        "credential" => KcuUserDataScope::Credential,
        _ => return Err(reject(KcuRequestError::BadScope, "scope")),
    };
    let intent = match s("intent").as_str() {
        "network" => KcuNetIntent::Network,
        "render_login" => KcuNetIntent::RenderLogin,
        "embedded_web_view" => KcuNetIntent::EmbeddedWebView,
        "replace_login_page" => KcuNetIntent::ReplaceLoginPage,
        "open_system_browser" => KcuNetIntent::OpenSystemBrowser,
        _ => return Err(reject(KcuRequestError::BadIntent, "intent")),
    };
    let origin_role = match s("origin_role").as_str() {
        "plugin_host" => KcuProcessRole::PluginHost,
        "launcher_core" => KcuProcessRole::LauncherCore,
        "firewall_gateway" => KcuProcessRole::FirewallGateway,
        "system_browser" => KcuProcessRole::SystemBrowser,
        _ => return Err(reject(KcuRequestError::BadOrigin, "origin_role")),
    };
    Ok(KcuNetRequest {
        plugin_id,
        request_id,
        origin_role,
        method,
        target,
        body_bytes,
        scope,
        intent,
        declared_capability: s("declared_capability"),
        user_consent: v.get("user_consent").and_then(Value::as_bool).unwrap_or(false),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KcuFirewallRule {
    pub role: KcuProcessRole,
    pub action: String,
    pub ipv4: bool,
    pub ipv6: bool,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct KcuNetGate {
    egress: KcuEgressPolicy,
    grants: Vec<String>,
    window_count: u32,
    audit: Vec<String>,
}

impl Default for KcuNetGate {
    fn default() -> Self {
        Self::new()
    }
}

impl KcuNetGate {
    pub fn new() -> Self {
        Self {
            egress: KcuEgressPolicy::default(),
            grants: Vec::new(),
            window_count: 0,
            audit: Vec::new(),
        }
    }

    /// Explicit deployment configuration. A plugin can never call this: the
    /// launcher owns the policy object. All fields stay bounded.
    pub fn with_policy(egress: KcuEgressPolicy, grants: Vec<String>) -> Self {
        Self { egress, grants, window_count: 0, audit: Vec::new() }
    }

    pub fn submit(&mut self, r: &KcuNetRequest) -> KcuNetDecision {
        let d = self.evaluate(r);
        self.audit.push(format!(
            "[KCU] plugin-net-gate {} plugin={} intent={} scope={} request={}",
            d.code(),
            r.plugin_id,
            r.intent.code(),
            r.scope.code(),
            r.request_id
        ));
        d
    }

    fn evaluate(&mut self, r: &KcuNetRequest) -> KcuNetDecision {
        if r.origin_role != KcuProcessRole::PluginHost {
            return KcuNetDecision::DeniedForgedOrigin;
        }
        if r.intent != KcuNetIntent::Network {
            return KcuNetDecision::DeniedPhishingSurface;
        }
        if r.scope == KcuUserDataScope::Credential {
            return KcuNetDecision::DeniedCredentialScope;
        }
        if r.scope.needs_consent() && !r.user_consent {
            return KcuNetDecision::DeniedUserConsentMissing;
        }
        if self.egress.deny_all || !self.egress.owner_approved || !self.egress.user_approved {
            return KcuNetDecision::DeniedEgressBlocked;
        }
        if !self.egress.host_allowed(&r.target) {
            return KcuNetDecision::DeniedHostNotAllowed;
        }
        if self.egress.https_only && !r.target.starts_with("https:") {
            return KcuNetDecision::DeniedInsecureScheme;
        }
        if r.body_bytes > self.egress.max_request_bytes {
            return KcuNetDecision::DeniedOversize;
        }
        if !self.grants.iter().any(|g| g == &r.declared_capability) {
            return KcuNetDecision::DeniedCapabilityMissing;
        }
        if self.window_count >= self.egress.rate_per_window {
            return KcuNetDecision::DeniedRateLimited;
        }
        self.window_count += 1;
        KcuNetDecision::Forwarded
    }

    /// Only the launcher may build a response. Credentials, cookies and
    /// authorization headers are stripped before the bytes reach the plugin.
    pub fn build_response(
        &self,
        decision: KcuNetDecision,
        request_id: &str,
        status_class: &str,
        body_bytes: u32,
    ) -> Option<KcuNetResponse> {
        if decision != KcuNetDecision::Forwarded || body_bytes > self.egress.max_response_bytes {
            return None;
        }
        Some(KcuNetResponse {
            origin: KCU_NET_ORIGIN_LAUNCHER.to_string(),
            request_id: request_id.to_string(),
            status_class: status_class.to_string(),
            body_bytes,
            stripped: true,
            from_gateway: true,
        })
    }

    pub fn verify_response_origin(&self, resp: &KcuNetResponse, expected_request_id: &str) -> bool {
        resp.origin == KCU_NET_ORIGIN_LAUNCHER
            && resp.request_id == expected_request_id
            && resp.stripped
            && resp.from_gateway
    }

    pub fn firewall_plan(&self) -> Vec<KcuFirewallRule> {
        vec![
            KcuFirewallRule {
                role: KcuProcessRole::PluginHost,
                action: "deny_all_egress".to_string(),
                ipv4: true,
                ipv6: true,
                note: "plugin_process_no_direct_socket".to_string(),
            },
            KcuFirewallRule {
                role: KcuProcessRole::LauncherCore,
                action: "allow_sole_egress".to_string(),
                ipv4: true,
                ipv6: true,
                note: "launcher_forwards_and_returns".to_string(),
            },
            KcuFirewallRule {
                role: KcuProcessRole::FirewallGateway,
                action: "loopback_ipc_only".to_string(),
                ipv4: true,
                ipv6: true,
                note: "local_channel_no_wan_bind".to_string(),
            },
        ]
    }

    pub fn login_surface_policy(&self) -> Value {
        json!({
            "microsoft_login_owner": KCU_NET_SOLE_EGRESS,
            "embedded_web_view": "denied",
            "plugin_render_login": "denied_phishing_surface",
            "plugin_replace_login_page": "denied_phishing_surface",
            "plugin_open_system_browser": "denied_phishing_surface",
            "system_browser_pkce": "launcher_only",
            "loopback_listener_owner": KCU_NET_SOLE_EGRESS,
            "login_page_digest_ref": KCU_LOGIN_DIGEST_V1,
            "login_page_lock_ref": "lightweight.login.page",
        })
    }

    pub fn data_residency(&self) -> Value {
        json!({
            "holder": "user_launcher",
            "plugin_raw_access": false,
            "egress": "only_via_launcher",
            "consent": "per_item",
            "credential": "never",
            "audit": "code_only_no_body_no_secret",
        })
    }

    pub fn status(&self) -> Value {
        json!({
            "gate_id": KCU_NET_GATE_ID,
            "topology": "plugin_host_process_egress_denied",
            "sole_egress": KCU_NET_SOLE_EGRESS,
            "ipc_kinds": [KcuIpcKind::WindowsNamedPipe.code(), KcuIpcKind::UnixDomainSocket.code(), KcuIpcKind::StdioFramed.code()],
            "request_envelope": KCU_NET_REQUEST_ENVELOPE,
            "response_envelope": KCU_NET_RESPONSE_ENVELOPE,
            "egress_deny_all": self.egress.deny_all,
            "owner_approved": self.egress.owner_approved,
            "user_approved": self.egress.user_approved,
            "grants": self.grants,
            "window_count": self.window_count,
            "process_started": false,
            "firewall_installed": false,
            "real_forwarding": false,
        })
    }

    pub fn audit_lines(&self) -> &[String] {
        &self.audit
    }

    pub fn contract_snapshot() -> Value {
        json!({
            "gate_id": KCU_NET_GATE_ID,
            "roles": ["launcher_core", "plugin_host", "firewall_gateway", "system_browser"],
            "ipc_kinds": ["windows_named_pipe", "unix_domain_socket", "stdio_framed"],
            "scopes": ["none", "public_profile", "settings_meta", "selected_file", "credential"],
            "intents": ["network", "render_login", "embedded_web_view", "replace_login_page", "open_system_browser"],
            "decisions": [
                "forwarded", "pending_user_consent", "denied_forged_origin",
                "denied_phishing_surface", "denied_credential_scope",
                "denied_user_consent_missing", "denied_egress_blocked",
                "denied_host_not_allowlisted", "denied_insecure_scheme",
                "denied_oversize", "denied_capability_missing", "denied_rate_limited"
            ],
            "defaults": ["deny_all_egress", "https_only", "per_item_consent", "credential_never"],
            "rule": "plugin_no_direct_socket_launcher_forwards_and_returns",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_json() -> Value {
        json!({
            "plugin_id": "com.kcu.alpha",
            "request_id": "req-001",
            "origin_role": "plugin_host",
            "method": "GET",
            "target": "https:api.example.test/v1",
            "body_bytes": 0,
            "scope": "none",
            "intent": "network",
            "declared_capability": "net.read",
            "user_consent": false
        })
    }

    fn req() -> KcuNetRequest {
        parse_net_request(&base_json().to_string()).unwrap_or_else(|_| KcuNetRequest {
            plugin_id: "com.kcu.alpha".to_string(),
            request_id: "req-001".to_string(),
            origin_role: KcuProcessRole::PluginHost,
            method: "GET".to_string(),
            target: "https:api.example.test/v1".to_string(),
            body_bytes: 0,
            scope: KcuUserDataScope::None,
            intent: KcuNetIntent::Network,
            declared_capability: "net.read".to_string(),
            user_consent: false,
        })
    }

    fn open_gate() -> KcuNetGate {
        let e = KcuEgressPolicy {
            deny_all: false,
            https_only: true,
            host_allowlist: vec!["https:api.example.test/v1".to_string()],
            max_request_bytes: KCU_NET_MAX_REQUEST_BYTES,
            max_response_bytes: KCU_NET_MAX_RESPONSE_BYTES,
            timeout_ms: 30_000,
            rate_per_window: 3,
            owner_approved: true,
            user_approved: true,
        };
        KcuNetGate::with_policy(e, vec!["net.read".to_string()])
    }

    #[test]
    fn default_gate_denies_every_plugin_egress() {
        let mut g = KcuNetGate::new();
        assert_eq!(g.submit(&req()), KcuNetDecision::DeniedEgressBlocked);
        assert_eq!(g.status()["egress_deny_all"].as_bool(), Some(true));
        assert_eq!(g.status()["process_started"].as_bool(), Some(false));
        assert_eq!(g.status()["firewall_installed"].as_bool(), Some(false));
        assert_eq!(g.status()["real_forwarding"].as_bool(), Some(false));
    }

    #[test]
    fn firewall_plan_denies_plugin_and_keeps_launcher_as_sole_egress() {
        let p = KcuNetGate::new().firewall_plan();
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].role, KcuProcessRole::PluginHost);
        assert_eq!(p[0].action, "deny_all_egress");
        assert!(p[0].ipv4 && p[0].ipv6);
        assert_eq!(p[1].role, KcuProcessRole::LauncherCore);
        assert_eq!(p[1].action, "allow_sole_egress");
        assert_eq!(p[2].action, "loopback_ipc_only");
    }

    #[test]
    fn plugin_cannot_render_or_replace_the_login_surface() {
        let mut g = open_gate();
        for intent in ["render_login", "embedded_web_view", "replace_login_page", "open_system_browser"] {
            let mut v = base_json();
            v["intent"] = json!(intent);
            let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
            assert_eq!(g.submit(&r), KcuNetDecision::DeniedPhishingSurface, "intent={}", intent);
        }
        let p = g.login_surface_policy();
        assert_eq!(p["microsoft_login_owner"], KCU_NET_SOLE_EGRESS);
        assert_eq!(p["embedded_web_view"], "denied");
        assert_eq!(p["system_browser_pkce"], "launcher_only");
        assert_eq!(p["loopback_listener_owner"], KCU_NET_SOLE_EGRESS);
        assert_eq!(p["login_page_digest_ref"], KCU_LOGIN_DIGEST_V1);
    }

    #[test]
    fn forged_launcher_origin_is_refused_before_policy() {
        let mut g = open_gate();
        let mut v = base_json();
        v["origin_role"] = json!("launcher_core");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedForgedOrigin);
    }

    #[test]
    fn credential_scope_is_never_granted_even_with_consent() {
        let mut g = open_gate();
        let mut v = base_json();
        v["scope"] = json!("credential");
        v["user_consent"] = json!(true);
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedCredentialScope);
    }

    #[test]
    fn user_data_scope_needs_per_item_consent() {
        let mut g = open_gate();
        let mut v = base_json();
        v["scope"] = json!("public_profile");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedUserConsentMissing);
        v["user_consent"] = json!(true);
        let r2 = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r2), KcuNetDecision::Forwarded);
        let d = g.data_residency();
        assert_eq!(d["holder"], "user_launcher");
        assert_eq!(d["plugin_raw_access"].as_bool(), Some(false));
        assert_eq!(d["credential"], "never");
    }

    #[test]
    fn host_allowlist_scheme_and_capability_are_enforced() {
        let mut g = open_gate();
        let mut v = base_json();
        v["target"] = json!("https:evil.example.test/v1");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedHostNotAllowed);
        let mut v = base_json();
        v["target"] = json!("http:api.example.test/v1");
        let r2 = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r2), KcuNetDecision::DeniedHostNotAllowed);
        let mut v = base_json();
        v["declared_capability"] = json!("net.admin");
        let r3 = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r3), KcuNetDecision::DeniedCapabilityMissing);
    }

    #[test]
    fn insecure_scheme_is_denied_when_host_is_allowlisted() {
        let e = KcuEgressPolicy {
            deny_all: false,
            https_only: true,
            host_allowlist: vec!["http:api.example.test/v1".to_string()],
            max_request_bytes: KCU_NET_MAX_REQUEST_BYTES,
            max_response_bytes: KCU_NET_MAX_RESPONSE_BYTES,
            timeout_ms: 30_000,
            rate_per_window: 3,
            owner_approved: true,
            user_approved: true,
        };
        let mut g = KcuNetGate::with_policy(e, vec!["net.read".to_string()]);
        let mut v = base_json();
        v["target"] = json!("http:api.example.test/v1");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedInsecureScheme);
    }

    #[test]
    fn oversize_and_rate_limit_are_bounded() {
        let mut g = open_gate();
        let mut v = base_json();
        v["body_bytes"] = json!(KCU_NET_MAX_REQUEST_BYTES + 1);
        assert_eq!(parse_net_request(&v.to_string()).unwrap_err().code.code(), "bad_body");
        let r = req();
        assert_eq!(g.submit(&r), KcuNetDecision::Forwarded);
        assert_eq!(g.submit(&r), KcuNetDecision::Forwarded);
        assert_eq!(g.submit(&r), KcuNetDecision::Forwarded);
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedRateLimited);
    }

    #[test]
    fn only_forwarded_requests_produce_a_launcher_owned_response() {
        let g = open_gate();
        assert!(g.build_response(KcuNetDecision::DeniedEgressBlocked, "req-001", "2xx", 10).is_none());
        let resp = g.build_response(KcuNetDecision::Forwarded, "req-001", "2xx", 128)
            .unwrap_or(KcuNetResponse {
                origin: String::new(), request_id: String::new(), status_class: String::new(),
                body_bytes: 0, stripped: false, from_gateway: false,
            });
        assert_eq!(resp.origin, KCU_NET_ORIGIN_LAUNCHER);
        assert_eq!(resp.request_id, "req-001");
        assert!(resp.stripped && resp.from_gateway);
        assert!(g.verify_response_origin(&resp, "req-001"));
        assert!(!g.verify_response_origin(&resp, "req-999"));
        let mut fake = resp.clone();
        fake.origin = KCU_NET_ORIGIN_PLUGIN.to_string();
        assert!(!g.verify_response_origin(&fake, "req-001"));
        let mut dirty = resp.clone();
        dirty.stripped = false;
        assert!(!g.verify_response_origin(&dirty, "req-001"));
        assert!(g.build_response(KcuNetDecision::Forwarded, "req-001", "2xx", KCU_NET_MAX_RESPONSE_BYTES + 1).is_none());
    }

    #[test]
    fn request_parser_rejects_bad_ids_methods_and_intents() {
        let mut v = base_json();
        v["plugin_id"] = json!("Alpha");
        assert_eq!(parse_net_request(&v.to_string()).unwrap_err().code.code(), "bad_plugin_id");
        let mut v = base_json();
        v["method"] = json!("TRACE");
        assert_eq!(parse_net_request(&v.to_string()).unwrap_err().code.code(), "bad_method");
        let mut v = base_json();
        v["intent"] = json!("steal_token");
        assert_eq!(parse_net_request(&v.to_string()).unwrap_err().code.code(), "bad_intent");
        assert_eq!(parse_net_request("not-json").unwrap_err().code.code(), "bad_json");
        assert_eq!(parse_net_request(&base_json().to_string()).unwrap().method, "GET");
    }

    #[test]
    fn audit_is_code_only_and_never_carries_targets_or_bodies() {
        let mut g = open_gate();
        let _ = g.submit(&req());
        let mut v = base_json();
        v["intent"] = json!("replace_login_page");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        let _ = g.submit(&r);
        assert_eq!(g.audit_lines().len(), 2);
        for line in g.audit_lines() {
            assert!(line.starts_with("[KCU] "));
            assert!(!line.contains('\n'));
            assert!(!line.contains("api.example.test"));
            assert!(!line.contains("body"));
        }
    }

    #[test]
    fn contract_snapshot_and_status_expose_the_isolation_model() {
        let s = KcuNetGate::contract_snapshot();
        assert_eq!(s["rule"], "plugin_no_direct_socket_launcher_forwards_and_returns");
        assert_eq!(s["defaults"][0], "deny_all_egress");
        assert_eq!(s["decisions"].as_array().map(|v| v.len()), Some(12usize));
        let st = KcuNetGate::new().status();
        assert_eq!(st["topology"], "plugin_host_process_egress_denied");
        assert_eq!(st["sole_egress"], KCU_NET_SOLE_EGRESS);
        assert_eq!(st["request_envelope"], KCU_NET_REQUEST_ENVELOPE);
        assert_eq!(st["response_envelope"], KCU_NET_RESPONSE_ENVELOPE);
    }
}
