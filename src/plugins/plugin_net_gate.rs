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
    PendingHardPrompt,
    DeniedForbiddenCapability,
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
            KcuNetDecision::PendingHardPrompt => "pending_hard_prompt",
            KcuNetDecision::DeniedForbiddenCapability => "denied_forbidden_capability",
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
    authz: KcuGrantGate,
    deploy: KcuDeploymentProfile,
    bridge: KcuLoginBridge,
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
            authz: KcuGrantGate::new(),
            deploy: KcuDeploymentProfile::new(),
            bridge: KcuLoginBridge::new(),
        }
    }

    /// Explicit deployment configuration. A plugin can never call this: the
    /// launcher owns the policy object. All fields stay bounded.
    pub fn with_policy(egress: KcuEgressPolicy, grants: Vec<String>) -> Self {
        Self {
            egress, grants, window_count: 0, audit: Vec::new(),
            authz: KcuGrantGate::new(),
            deploy: KcuDeploymentProfile::new(),
            bridge: KcuLoginBridge::new(),
        }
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
        let grant = self.authz.authorize(&r.declared_capability, r.scope);
        if grant == KcuGrantDecision::DeniedForbidden {
            return KcuNetDecision::DeniedForbiddenCapability;
        }
        if grant == KcuGrantDecision::HardPromptRequired {
            return KcuNetDecision::PendingHardPrompt;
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
        // An explicit high-risk hard-prompt confirmation is itself the grant;
        // it outranks the static capability list. Normal capabilities are
        // granted by default, so the static list only gates what is left.
        if grant != KcuGrantDecision::GrantedAfterHardPrompt
            && !self.grants.iter().any(|g| g == &r.declared_capability)
        {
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
            "consent": "normal_default_all_granted_high_risk_hard_prompt",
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
            "authz_normal_default": "all_granted",
            "authz_high_risk": "hard_prompt_required_non_skippable",
            "deploy": self.deploy.status(),
            "login_bridge_connected": true,
            "models": "pending_model_real_models_not_supplied",
            "process_started": false,
            "firewall_installed": false,
            "real_forwarding": false,
        })
    }

    pub fn audit_lines(&self) -> &[String] {
        &self.audit
    }

    pub fn authz(&mut self) -> &mut KcuGrantGate { &mut self.authz }
    pub fn deploy(&self) -> &KcuDeploymentProfile { &self.deploy }
    pub fn set_deploy(&mut self, d: KcuDeploymentProfile) { self.deploy = d; }
    pub fn bridge(&self) -> &KcuLoginBridge { &self.bridge }
    pub fn set_bridge(&mut self, b: KcuLoginBridge) { self.bridge = b; }

    pub fn owner_policy(&self) -> Value {
        json!({
            "authz": KcuGrantGate::new().policy(),
            "deploy": self.deploy.status(),
            "login_bridge": self.bridge.policy(),
            "models": "pending_model_real_models_not_supplied",
            "egress_still_denied_by_default": self.egress.deny_all,
            "note": "normal_all_granted_does_not_mean_direct_plugin_egress",
        })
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
                "denied_oversize", "denied_capability_missing", "denied_rate_limited",
                "pending_hard_prompt", "denied_forbidden_capability"
            ],
            "defaults": ["deny_all_egress", "https_only", "normal_all_granted",
                         "high_risk_hard_prompt", "credential_never"],
            "rule": "plugin_no_direct_socket_launcher_forwards_and_returns",
            "owner_106": ["models_not_given", "login_bridge_connected",
                          "deploy_all_selectable", "normal_all_granted",
                          "high_risk_hard_prompt"],
        })
    }
}


// ---------------------------------------------------------------------------
// 106 owner decisions (verbatim wording lives in the round documents):
//   models_not_given -> real translate / rank models are NOT supplied;
//              pending_model stays as-is and is never fabricated.
//   login_bridge_connected -> connect the system-browser + PKCE + loopback
//              bridge to the 104 login-page lock. Protocol computation runs;
//              the two OS actions stay host hooks.
//   deploy_all_selectable -> process model / IPC channel / egress isolation
//              are all selectable, none is hard-pinned.
//   normal_all_granted -> normal capabilities are granted by default.
//   high_risk_hard_prompt -> high-risk capabilities require a hard,
//              non-skippable prompt; credential scope stays permanently denied.
// ---------------------------------------------------------------------------

pub const KCU_AUTHZ_NORMAL_DEFAULT_GRANTED: bool = true;
pub const KCU_AUTHZ_HIGH_RISK_HARD_PROMPT: bool = true;

/// High-risk capabilities: never silently granted. A host UI must show a hard
/// prompt and pass an explicit confirmation back through confirm_hard_prompt.
/// Everything not listed here and not forbidden is a normal capability and is
/// granted by default.
pub const KCU_HIGH_RISK_CAPABILITIES: &[&str] = &[
    "egress.enable",
    "host.allowlist.change",
    "file.write",
    "file.delete",
    "process.kill",
    "network.exfil",
    "window.overlay.system",
    "plugin.install",
    "plugin.upgrade",
    "settings.write",
];

/// Permanently forbidden, not merely high-risk. A hard prompt cannot unlock
/// these: login page replacement stays behind the 104 owner key, credentials
/// never leave the user/launcher side, and the 101 locked/secure prefixes stay.
pub const KCU_FORBIDDEN_CAPABILITY_PREFIXES: &[&str] = &[
    "credential",
    "core.locked",
    "core.secure",
    "login.page.replace",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuGrantDecision {
    GrantedNormal,
    HardPromptRequired,
    GrantedAfterHardPrompt,
    DeniedForbidden,
}

impl KcuGrantDecision {
    pub fn code(&self) -> &'static str {
        match self {
            KcuGrantDecision::GrantedNormal => "granted_normal",
            KcuGrantDecision::HardPromptRequired => "hard_prompt_required",
            KcuGrantDecision::GrantedAfterHardPrompt => "granted_after_hard_prompt",
            KcuGrantDecision::DeniedForbidden => "denied_forbidden",
        }
    }
    pub fn allowed(&self) -> bool {
        matches!(self, KcuGrantDecision::GrantedNormal | KcuGrantDecision::GrantedAfterHardPrompt)
    }
}

#[derive(Debug, Clone)]
pub struct KcuGrantGate {
    normal_default_granted: bool,
    high_risk_requires_hard_prompt: bool,
    hard_confirmed: std::collections::BTreeMap<String, bool>,
    audit: Vec<String>,
}

impl Default for KcuGrantGate {
    fn default() -> Self { Self::new() }
}

impl KcuGrantGate {
    pub fn new() -> Self {
        Self {
            normal_default_granted: KCU_AUTHZ_NORMAL_DEFAULT_GRANTED,
            high_risk_requires_hard_prompt: KCU_AUTHZ_HIGH_RISK_HARD_PROMPT,
            hard_confirmed: std::collections::BTreeMap::new(),
            audit: Vec::new(),
        }
    }

    pub fn is_high_risk(cap: &str) -> bool {
        KCU_HIGH_RISK_CAPABILITIES.iter().any(|c| *c == cap)
    }

    pub fn is_forbidden(cap: &str, scope: KcuUserDataScope) -> bool {
        scope == KcuUserDataScope::Credential
            || KCU_FORBIDDEN_CAPABILITY_PREFIXES.iter().any(|p| cap.starts_with(p))
    }

    pub fn authorize(&mut self, cap: &str, scope: KcuUserDataScope) -> KcuGrantDecision {
        let d = if Self::is_forbidden(cap, scope) {
            KcuGrantDecision::DeniedForbidden
        } else if Self::is_high_risk(cap) {
            if self.high_risk_requires_hard_prompt
                && !self.hard_confirmed.get(cap).copied().unwrap_or(false)
            {
                KcuGrantDecision::HardPromptRequired
            } else {
                KcuGrantDecision::GrantedAfterHardPrompt
            }
        } else if self.normal_default_granted {
            KcuGrantDecision::GrantedNormal
        } else {
            KcuGrantDecision::HardPromptRequired
        };
        self.audit.push(format!(
            "[KCU] authz {} cap={} scope={}",
            d.code(), cap, scope.code()
        ));
        d
    }

    /// Only a real, explicit user confirmation can flip a high-risk capability.
    /// There is deliberately no "skip" or "silent grant" entry point.
    pub fn confirm_hard_prompt(&mut self, cap: &str, user_confirmed: bool) -> KcuGrantDecision {
        if !Self::is_high_risk(cap) || Self::is_forbidden(cap, KcuUserDataScope::None) {
            self.audit.push(format!("[KCU] authz denied_forbidden cap={}", cap));
            return KcuGrantDecision::DeniedForbidden;
        }
        if !user_confirmed {
            self.audit.push(format!("[KCU] authz hard_prompt_required cap={}", cap));
            return KcuGrantDecision::HardPromptRequired;
        }
        self.hard_confirmed.insert(cap.to_string(), true);
        self.audit.push(format!(
            "[KCU] authz granted_after_hard_prompt cap={}", cap
        ));
        KcuGrantDecision::GrantedAfterHardPrompt
    }

    pub fn policy(&self) -> Value {
        json!({
            "normal_default": "all_granted",
            "high_risk": "hard_prompt_required_non_skippable",
            "forbidden": "never_promptable",
            "credential": "never",
            "login_page_replace": "104_owner_key_only",
            "high_risk_list": KCU_HIGH_RISK_CAPABILITIES,
            "forbidden_prefixes": KCU_FORBIDDEN_CAPABILITY_PREFIXES,
            "hard_confirmed": self.hard_confirmed.keys().collect::<Vec<&String>>(),
        })
    }

    pub fn audit_lines(&self) -> &[String] { &self.audit }
}

// --- deploy_all_selectable: three switchable deployment dimensions ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuProcessModel {
    PerPluginProcess,
    SharedPluginHost,
    WasmComponent,
}
impl KcuProcessModel {
    pub fn code(&self) -> &'static str {
        match self {
            KcuProcessModel::PerPluginProcess => "per_plugin_process",
            KcuProcessModel::SharedPluginHost => "shared_plugin_host",
            KcuProcessModel::WasmComponent => "wasm_component",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "per_plugin_process" => Some(KcuProcessModel::PerPluginProcess),
            "shared_plugin_host" => Some(KcuProcessModel::SharedPluginHost),
            "wasm_component" => Some(KcuProcessModel::WasmComponent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuEgressIsolation {
    WfpPerProcess,
    NoSocketCapability,
    SystemFirewallScript,
}
impl KcuEgressIsolation {
    pub fn code(&self) -> &'static str {
        match self {
            KcuEgressIsolation::WfpPerProcess => "wfp_per_process",
            KcuEgressIsolation::NoSocketCapability => "no_socket_capability",
            KcuEgressIsolation::SystemFirewallScript => "system_firewall_script",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "wfp_per_process" => Some(KcuEgressIsolation::WfpPerProcess),
            "no_socket_capability" => Some(KcuEgressIsolation::NoSocketCapability),
            "system_firewall_script" => Some(KcuEgressIsolation::SystemFirewallScript),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct KcuDeploymentProfile {
    pub process_model: KcuProcessModel,
    pub ipc: KcuIpcKind,
    pub egress_isolation: KcuEgressIsolation,
}
impl Default for KcuDeploymentProfile {
    fn default() -> Self { Self::new() }
}
impl KcuDeploymentProfile {
    /// A recommended starting point, NOT a hard-pinned choice: every field is
    /// switchable through `with` / the CLI, and options() lists all of them.
    pub fn new() -> Self {
        Self {
            process_model: KcuProcessModel::SharedPluginHost,
            ipc: KcuIpcKind::WindowsNamedPipe,
            egress_isolation: KcuEgressIsolation::NoSocketCapability,
        }
    }
    pub fn with(process_model: KcuProcessModel, ipc: KcuIpcKind, egress_isolation: KcuEgressIsolation) -> Self {
        Self { process_model, ipc, egress_isolation }
    }
    pub fn options() -> Value {
        json!({
            "all_selectable": true,
            "hard_pinned": false,
            "process_model": ["per_plugin_process", "shared_plugin_host", "wasm_component"],
            "ipc": ["windows_named_pipe", "unix_domain_socket", "stdio_framed"],
            "egress_isolation": ["wfp_per_process", "no_socket_capability", "system_firewall_script"],
            "default": Self::new().status(),
        })
    }
    pub fn status(&self) -> Value {
        json!({
            "process_model": self.process_model.code(),
            "ipc": self.ipc.code(),
            "egress_isolation": self.egress_isolation.code(),
            "all_selectable": true,
        })
    }
}

// --- login_bridge_connected: system browser + PKCE + loopback, 104 lock ---

const KCU_SHA256_K: [u32; 64] = [
    0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
    0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
    0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
    0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
    0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
    0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
    0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
    0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
];

/// Minimal FIPS 180-4 SHA-256. The offline vendor tree has no sha2 crate, so
/// the bridge computes a standards-compliant S256 challenge in-tree; test
/// vectors below pin the implementation. Zero new dependencies.
pub fn kcu_sha256(input: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,
        0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(input.len() + 72);
    msg.extend_from_slice(input);
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let mut a=h[0];let mut b=h[1];let mut c=h[2];let mut d=h[3];
        let mut e=h[4];let mut f=h[5];let mut g=h[6];let mut hh=h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch)
                .wrapping_add(KCU_SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh=g;g=f;f=e;e=d.wrapping_add(t1);d=c;c=b;b=a;a=t1.wrapping_add(t2);
        }
        h[0]=h[0].wrapping_add(a);h[1]=h[1].wrapping_add(b);
        h[2]=h[2].wrapping_add(c);h[3]=h[3].wrapping_add(d);
        h[4]=h[4].wrapping_add(e);h[5]=h[5].wrapping_add(f);
        h[6]=h[6].wrapping_add(g);h[7]=h[7].wrapping_add(hh);
    }
    let mut out=[0u8;32];
    for i in 0..8 { out[i*4..i*4+4].copy_from_slice(&h[i].to_be_bytes()); }
    out
}

fn kcu_b64url(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let a = bytes[i] as u32;
        let b = if i + 1 < bytes.len() { bytes[i+1] as u32 } else { 0 };
        let c = if i + 2 < bytes.len() { bytes[i+2] as u32 } else { 0 };
        let n = (a << 16) | (b << 8) | c;
        s.push(T[((n >> 18) & 63) as usize] as char);
        s.push(T[((n >> 12) & 63) as usize] as char);
        if i + 1 < bytes.len() { s.push(T[((n >> 6) & 63) as usize] as char); }
        if i + 2 < bytes.len() { s.push(T[(n & 63) as usize] as char); }
        i += 3;
    }
    s
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KcuPkcePair {
    pub verifier: String,
    pub challenge: String,
    pub method: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KcuLoginComplete {
    pub state_valid: bool,
    pub code_present: bool,
    pub pkce_bound: bool,
    pub next: String,
}

#[derive(Debug, Clone)]
pub struct KcuLoginBridge {
    client_id: String,
    authorize_endpoint: String,
    redirect_uri: String,
    scope: String,
}

impl Default for KcuLoginBridge {
    fn default() -> Self { Self::new() }
}

impl KcuLoginBridge {
    /// Endpoints, client id and redirect uri are supplied by the host at deploy
    /// time. No real host, port or tenant is hard-pinned in this crate.
    pub fn new() -> Self {
        Self {
            client_id: String::new(),
            authorize_endpoint: String::new(),
            redirect_uri: String::new(),
            scope: "openid profile offline_access".to_string(),
        }
    }
    pub fn with_host(client_id: &str, authorize_endpoint: &str, redirect_uri: &str) -> Self {
        Self {
            client_id: client_id.to_string(),
            authorize_endpoint: authorize_endpoint.to_string(),
            redirect_uri: redirect_uri.to_string(),
            scope: "openid profile offline_access".to_string(),
        }
    }

    /// Computes the PKCE pair from a 32-byte seed provided by the host. The
    /// data layer does not invent entropy and does not read the environment.
    pub fn begin(&self, seed: &[u8; 32]) -> KcuPkcePair {
        let v = hex::encode(kcu_sha256(seed));
        let mut st_in = Vec::with_capacity(37);
        st_in.extend_from_slice(seed);
        st_in.extend_from_slice(b"kcu.state");
        let st = hex::encode(&kcu_sha256(&st_in)[..16]);
        KcuPkcePair {
            challenge: kcu_b64url(&kcu_sha256(v.as_bytes())),
            verifier: v,
            method: "S256".to_string(),
            state: st,
        }
    }

    pub fn authorize_url(&self, pair: &KcuPkcePair) -> String {
        use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
        let enc = |s: &str| utf8_percent_encode(s, NON_ALPHANUMERIC).to_string();
        let mut u = String::new();
        u.push_str(&self.authorize_endpoint);
        u.push_str("?response_type=code&client_id=");
        u.push_str(&enc(&self.client_id));
        u.push_str("&redirect_uri=");
        u.push_str(&enc(&self.redirect_uri));
        u.push_str("&scope=");
        u.push_str(&enc(&self.scope));
        u.push_str("&code_challenge=");
        u.push_str(&enc(&pair.challenge));
        u.push_str("&code_challenge_method=S256&state=");
        u.push_str(&enc(&pair.state));
        u
    }

    pub fn complete(&self, pair: &KcuPkcePair, code: &str, state: &str) -> KcuLoginComplete {
        let a = state.as_bytes();
        let b = pair.state.as_bytes();
        let mut diff = 0u8;
        if a.len() == b.len() {
            for i in 0..a.len() { diff |= a[i] ^ b[i]; }
        } else { diff = 1; }
        KcuLoginComplete {
            state_valid: diff == 0,
            code_present: !code.is_empty() && code.len() <= 4096,
            pkce_bound: true,
            next: "launcher_token_exchange".to_string(),
        }
    }

    /// The bridge is wired to the 104 login-page lock: the built-in page stays
    /// pinned by its compile-time digest, the owner key is the only way to
    /// replace it, and no plugin may own the browser or the loopback listener.
    pub fn policy(&self) -> Value {
        json!({
            "connected": true,
            "mode": "system_browser_pkce_loopback",
            "owner": KCU_NET_SOLE_EGRESS,
            "login_page_id": crate::lightweight::kcu_login_lock::KCU_LOGIN_PAGE_ID,
            "login_page_digest_ref": KCU_LOGIN_DIGEST_V1,
            "login_page_replace": "104_owner_key_only",
            "embedded_web_view": "denied",
            "plugin_render_login": "denied_phishing_surface",
            "plugin_open_system_browser": "denied_phishing_surface",
            "system_browser_owner": KCU_NET_SOLE_EGRESS,
            "loopback_listener_owner": KCU_NET_SOLE_EGRESS,
            "loopback_port": "host_supplied_dynamic_not_hardpinned",
            "pkce_method": "S256",
            "sha256": "in_tree_fips180_4_vendor_has_no_sha2",
            "host_hooks": {
                "launch_system_browser": "unstarted",
                "bind_loopback_listener": "unstarted",
                "token_exchange": "unstarted",
            },
            "plugin_can_own_any_of_these": false,
        })
    }

    pub fn status(&self) -> Value {
        json!({
            "connected": true,
            "client_id_configured": !self.client_id.is_empty(),
            "authorize_endpoint_configured": !self.authorize_endpoint.is_empty(),
            "redirect_uri_configured": !self.redirect_uri.is_empty(),
            "no_hardpinned_host_or_port": true,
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
    fn normal_data_scope_is_granted_by_default_and_high_risk_needs_hard_prompt() {
        let mut g = open_gate();
        let mut v = base_json();
        v["scope"] = json!("public_profile");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        // 106: normal capability + ordinary scope = granted by default, no
        // per-item consent prompt. Forwarding still needs the egress policy.
        assert_eq!(g.submit(&r), KcuNetDecision::Forwarded);
        v["declared_capability"] = json!("egress.enable");
        let hr = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&hr), KcuNetDecision::PendingHardPrompt);
        assert_eq!(g.authz().confirm_hard_prompt("file.delete", false).code(), "hard_prompt_required");
        assert_eq!(g.authz().confirm_hard_prompt("egress.enable", true).code(), "granted_after_hard_prompt");
        assert_eq!(g.submit(&hr), KcuNetDecision::Forwarded);
        let d = g.data_residency();
        assert_eq!(d["holder"], "user_launcher");
        assert_eq!(d["plugin_raw_access"].as_bool(), Some(false));
        assert_eq!(d["credential"], "never");
        assert_eq!(d["consent"], "normal_default_all_granted_high_risk_hard_prompt");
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
        assert_eq!(s["decisions"].as_array().map(|v| v.len()), Some(14usize));
        let st = KcuNetGate::new().status();
        assert_eq!(st["topology"], "plugin_host_process_egress_denied");
        assert_eq!(st["sole_egress"], KCU_NET_SOLE_EGRESS);
        assert_eq!(st["request_envelope"], KCU_NET_REQUEST_ENVELOPE);
        assert_eq!(st["response_envelope"], KCU_NET_RESPONSE_ENVELOPE);
    }
    #[test]
    fn sha256_vectors_and_b64url_are_standards_compliant() {
        assert_eq!(hex::encode(kcu_sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex::encode(kcu_sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(kcu_b64url(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(kcu_b64url(&[0x00]), "AA");
    }

    #[test]
    fn owner_106_defaults_are_all_granted_high_risk_hard_prompt_and_forbidden_never() {
        let mut a = KcuGrantGate::new();
        assert_eq!(a.authorize("host.uuid.v5", KcuUserDataScope::None).code(), "granted_normal");
        assert_eq!(a.authorize("i18n.read", KcuUserDataScope::PublicProfile).code(), "granted_normal");
        assert_eq!(a.authorize("file.delete", KcuUserDataScope::None).code(), "hard_prompt_required");
        assert_eq!(a.authorize("credential.read", KcuUserDataScope::None).code(), "denied_forbidden");
        assert_eq!(a.authorize("net.read", KcuUserDataScope::Credential).code(), "denied_forbidden");
        assert_eq!(a.authorize("login.page.replace", KcuUserDataScope::None).code(), "denied_forbidden");
        assert_eq!(a.confirm_hard_prompt("credential.read", true).code(), "denied_forbidden");
        assert_eq!(a.confirm_hard_prompt("login.page.replace", true).code(), "denied_forbidden");
        let p = a.policy();
        assert_eq!(p["normal_default"], "all_granted");
        assert_eq!(p["high_risk"], "hard_prompt_required_non_skippable");
        assert_eq!(p["credential"], "never");
        assert_eq!(p["login_page_replace"], "104_owner_key_only");
        assert_eq!(p["high_risk_list"].as_array().map(|v| v.len()), Some(10usize));
        for line in a.audit_lines() {
            assert!(line.starts_with("[KCU] authz "));
            assert!(!line.contains('\n'));
        }
    }

    #[test]
    fn all_three_deploy_dimensions_are_selectable_not_hard_pinned() {
        let o = KcuDeploymentProfile::options();
        assert_eq!(o["all_selectable"].as_bool(), Some(true));
        assert_eq!(o["hard_pinned"].as_bool(), Some(false));
        assert_eq!(o["process_model"].as_array().map(|v| v.len()), Some(3usize));
        assert_eq!(o["ipc"].as_array().map(|v| v.len()), Some(3usize));
        assert_eq!(o["egress_isolation"].as_array().map(|v| v.len()), Some(3usize));
        let d = KcuDeploymentProfile::with(
            KcuProcessModel::WasmComponent,
            KcuIpcKind::UnixDomainSocket,
            KcuEgressIsolation::WfpPerProcess,
        );
        assert_eq!(d.status()["process_model"], "wasm_component");
        assert_eq!(d.status()["ipc"], "unix_domain_socket");
        assert_eq!(d.status()["egress_isolation"], "wfp_per_process");
        assert_eq!(KcuProcessModel::parse("per_plugin_process").map(|x| x.code()), Some("per_plugin_process"));
        assert_eq!(KcuEgressIsolation::parse("system_firewall_script").map(|x| x.code()), Some("system_firewall_script"));
        assert_eq!(KcuProcessModel::parse("nope"), None);
    }

    #[test]
    fn login_bridge_is_connected_to_104_lock_and_pkce_computation_runs() {
        let b = KcuLoginBridge::with_host("kcu-client", "host.example.test/authorize", "host.example.test/callback");
        let seed = [7u8; 32];
        let pair = b.begin(&seed);
        assert_eq!(pair.method, "S256");
        assert_eq!(pair.verifier.len(), 64);
        assert_eq!(pair.challenge.len(), 43);
        assert_eq!(pair.state.len(), 32);
        assert!(pair.verifier.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(pair.challenge.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        let url = b.authorize_url(&pair);
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains(&pair.state));
        assert!(!url.contains(&pair.verifier));
        let ok = b.complete(&pair, "auth-code", &pair.state);
        assert!(ok.state_valid && ok.code_present && ok.pkce_bound);
        assert_eq!(ok.next, "launcher_token_exchange");
        let bad = b.complete(&pair, "auth-code", "forged-state");
        assert_eq!(bad.state_valid, false);
        let p = b.policy();
        assert_eq!(p["connected"].as_bool(), Some(true));
        assert_eq!(p["owner"], KCU_NET_SOLE_EGRESS);
        assert_eq!(p["login_page_digest_ref"], KCU_LOGIN_DIGEST_V1);
        assert_eq!(p["login_page_replace"], "104_owner_key_only");
        assert_eq!(p["embedded_web_view"], "denied");
        assert_eq!(p["system_browser_owner"], KCU_NET_SOLE_EGRESS);
        assert_eq!(p["loopback_listener_owner"], KCU_NET_SOLE_EGRESS);
        assert_eq!(p["loopback_port"], "host_supplied_dynamic_not_hardpinned");
        assert_eq!(p["plugin_can_own_any_of_these"].as_bool(), Some(false));
        assert_eq!(p["host_hooks"]["launch_system_browser"], "unstarted");
        assert_eq!(b.status()["no_hardpinned_host_or_port"].as_bool(), Some(true));
    }

    #[test]
    fn net_gate_owner_policy_exposes_all_five_106_decisions() {
        let g = KcuNetGate::new();
        let p = g.owner_policy();
        assert_eq!(p["authz"]["normal_default"], "all_granted");
        assert_eq!(p["authz"]["high_risk"], "hard_prompt_required_non_skippable");
        assert_eq!(p["deploy"]["all_selectable"].as_bool(), Some(true));
        assert_eq!(p["login_bridge"]["connected"].as_bool(), Some(true));
        assert_eq!(p["models"], "pending_model_real_models_not_supplied");
        assert_eq!(p["egress_still_denied_by_default"].as_bool(), Some(true));
        assert_eq!(p["note"], "normal_all_granted_does_not_mean_direct_plugin_egress");
        let s = g.status();
        assert_eq!(s["authz_normal_default"], "all_granted");
        assert_eq!(s["authz_high_risk"], "hard_prompt_required_non_skippable");
        assert_eq!(s["login_bridge_connected"].as_bool(), Some(true));
        assert_eq!(s["models"], "pending_model_real_models_not_supplied");
        assert_eq!(s["process_started"].as_bool(), Some(false));
    }

    #[test]
    fn forbidden_capability_stays_denied_even_with_hard_prompt_confirmed() {
        let mut g = open_gate();
        let mut v = base_json();
        v["declared_capability"] = json!("credential.read");
        let r = parse_net_request(&v.to_string()).unwrap_or_else(|_| req());
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedForbiddenCapability);
        assert_eq!(g.authz().confirm_hard_prompt("credential.read", true).code(), "denied_forbidden");
        assert_eq!(g.submit(&r), KcuNetDecision::DeniedForbiddenCapability);
    }

}
