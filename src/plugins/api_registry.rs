//! 101: unified plugin API registry and developer facade.
//!
//! Design borrowed from public plugin systems: a single ordered registry
//! (BTreeMap avoids link-order dependence seen in `inventory`), JSON-only
//! payloads across boundaries (loadr / abi_stable / Extism), capability
//! probing, and priority-ordered decorating overlays (Farm / gpui RootPlugin).
//!
//! Open by default. Only two prefix families and a small sensitive capability
//! set are withheld; everything else can be registered by any plugin.
//! Native library dispatch is not executed here: handlers are process-local
//! function pointers and each entry also carries a C-ABI symbol anchor for
//! the future dlopen bridge.
use crate::core::envelope::{Envelope, Kind};
use semver::{Version, VersionReq};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const API_SCHEMA: u32 = 1;
pub const EVENT_TARGET: &str = "plugin.api";
pub const MAX_APIS: usize = 256;
pub const MAX_OVERLAYS: usize = 128;
pub const MAX_ID_BYTES: usize = 128;
pub const MAX_PROVIDER_BYTES: usize = 128;
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
pub const MAX_CAPABILITIES: usize = 16;
pub const PLUGIN_PREFIX: &str = "plugin.";
pub const SEED_TARGET: &str = "map.seed";

/// Security-only withheld namespaces. Plugins may still probe them.
pub const RESERVED_PREFIXES: &[&str] = &["core.locked.", "core.secure."];
/// Security-only withheld capabilities. Host registrations may carry them.
pub const SENSITIVE_CAPABILITIES: &[&str] = &[
    "credential", "private_key", "file_delete", "process_kill", "network_exfil",
];
/// Built-in APIs that exist but are never open for plugin registration.
pub const HOST_ONLY_APIS: &[&str] = &[
    "core.locked.settings", "core.locked.about", "core.secure.credentials",
];
pub const HOST_PROVIDER: &str = "host";

pub type ApiFn = fn(&Value) -> Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    Present,
    Absent,
    Locked,
    VersionMismatch,
}

impl Probe {
    pub fn code(&self) -> &'static str {
        match self {
            Probe::Present => "present",
            Probe::Absent => "absent",
            Probe::Locked => "locked",
            Probe::VersionMismatch => "version_mismatch",
        }
    }
    pub fn is_available(&self) -> bool {
        *self == Probe::Present
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterResult {
    Ok,
    Duplicate,
    Reserved,
    InvalidId,
    InvalidVersion,
    TooMany,
    Sensitive,
}

impl RegisterResult {
    pub fn code(&self) -> &'static str {
        match self {
            RegisterResult::Ok => "ok",
            RegisterResult::Duplicate => "duplicate",
            RegisterResult::Reserved => "reserved",
            RegisterResult::InvalidId => "invalid_id",
            RegisterResult::InvalidVersion => "invalid_version",
            RegisterResult::TooMany => "too_many",
            RegisterResult::Sensitive => "sensitive",
        }
    }
    pub fn accepted(&self) -> bool {
        *self == RegisterResult::Ok
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayResult {
    Ok,
    ReservedTarget,
    DuplicateLayer,
    TooMany,
    InvalidId,
}

impl OverlayResult {
    pub fn code(&self) -> &'static str {
        match self {
            OverlayResult::Ok => "ok",
            OverlayResult::ReservedTarget => "reserved_target",
            OverlayResult::DuplicateLayer => "duplicate_layer",
            OverlayResult::TooMany => "too_many",
            OverlayResult::InvalidId => "invalid_id",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallOutcome {
    Ok,
    Absent,
    Locked,
    VersionMismatch,
    PayloadTooLarge,
}

impl CallOutcome {
    pub fn code(&self) -> &'static str {
        match self {
            CallOutcome::Ok => "ok",
            CallOutcome::Absent => "absent",
            CallOutcome::Locked => "locked",
            CallOutcome::VersionMismatch => "version_mismatch",
            CallOutcome::PayloadTooLarge => "payload_too_large",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApiEntry {
    pub id: String,
    pub provider: String,
    pub version: String,
    pub handler: ApiFn,
    pub capabilities: Vec<String>,
    /// C-ABI symbol anchor for the future libloading bridge. Not resolved here.
    pub symbol: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiDescriptor {
    pub id: String,
    pub provider: String,
    pub version: String,
    pub capabilities: Vec<String>,
    pub symbol: String,
}

#[derive(Debug, Clone)]
pub struct CallResult {
    pub outcome: CallOutcome,
    pub value: Value,
    pub envelope: Envelope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayLayer {
    pub target: String,
    pub layer_id: String,
    pub provider: String,
    pub priority: i32,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedView {
    pub target: String,
    /// Original value is never rewritten by an overlay.
    pub base: Value,
    pub layers: Vec<OverlayLayer>,
    /// Base with every layer merged on top, lowest priority first.
    pub effective: Value,
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_BYTES
        && s.is_ascii()
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        && !s.contains("..")
}

fn is_reserved(id: &str) -> bool {
    RESERVED_PREFIXES.iter().any(|p| id.starts_with(p)) || HOST_ONLY_APIS.contains(&id)
}

fn payload_size(v: &Value) -> usize {
    serde_json::to_string(v).map(|s| s.len()).unwrap_or(usize::MAX)
}

#[derive(Debug, Default, Clone)]
pub struct ApiRegistry {
    apis: BTreeMap<String, ApiEntry>,
    overlays: BTreeMap<String, Vec<OverlayLayer>>,
}

impl ApiRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.apis.len()
    }
    pub fn is_empty(&self) -> bool {
        self.apis.is_empty()
    }

    /// Register an API. Open by default: any id outside the reserved families
    /// is accepted, including ids owned by another plugin's namespace.
    pub fn register(
        &mut self,
        id: &str,
        provider: &str,
        version: &str,
        handler: ApiFn,
        capabilities: &[&str],
    ) -> RegisterResult {
        if !valid_id(id) || !valid_id(provider) {
            return RegisterResult::InvalidId;
        }
        if provider != HOST_PROVIDER && is_reserved(id) {
            return RegisterResult::Reserved;
        }
        if Version::parse(version).is_err() {
            return RegisterResult::InvalidVersion;
        }
        if capabilities.len() > MAX_CAPABILITIES {
            return RegisterResult::InvalidId;
        }
        if provider != HOST_PROVIDER
            && capabilities.iter().any(|c| SENSITIVE_CAPABILITIES.contains(c))
        {
            return RegisterResult::Sensitive;
        }
        if self.apis.contains_key(id) {
            return RegisterResult::Duplicate;
        }
        if self.apis.len() >= MAX_APIS {
            return RegisterResult::TooMany;
        }
        let caps = capabilities.iter().map(|s| (*s).to_string()).collect();
        let symbol = format!("kcu_api_{}", id.replace(['.', '-'], "_"));
        self.apis.insert(
            id.to_string(),
            ApiEntry {
                id: id.to_string(),
                provider: provider.to_string(),
                version: version.to_string(),
                handler,
                capabilities: caps,
                symbol,
            },
        );
        RegisterResult::Ok
    }

    /// Ask whether an API exists. Reserved / host-only APIs report Locked
    /// rather than Absent, so callers can tell "exists but withheld" apart.
    pub fn probe(&self, id: &str, requirement: Option<&str>) -> Probe {
        if is_reserved(id) {
            return Probe::Locked;
        }
        let Some(entry) = self.apis.get(id) else {
            return Probe::Absent;
        };
        if let Some(req) = requirement {
            let Ok(parsed) = VersionReq::parse(req) else {
                return Probe::VersionMismatch;
            };
            let Ok(ver) = Version::parse(&entry.version) else {
                return Probe::VersionMismatch;
            };
            if !parsed.matches(&ver) {
                return Probe::VersionMismatch;
            }
        }
        Probe::Present
    }

    pub fn exists(&self, id: &str) -> bool {
        self.probe(id, None) == Probe::Present
    }

    pub fn describe(&self, id: &str) -> Option<ApiDescriptor> {
        self.apis.get(id).map(|e| ApiDescriptor {
            id: e.id.clone(),
            provider: e.provider.clone(),
            version: e.version.clone(),
            capabilities: e.capabilities.clone(),
            symbol: e.symbol.clone(),
        })
    }

    pub fn list(&self, prefix: &str) -> Vec<String> {
        self.apis.keys().filter(|k| k.starts_with(prefix)).cloned().collect()
    }

    pub fn providers(&self) -> Vec<String> {
        let mut v: Vec<String> = self.apis.values().map(|e| e.provider.clone()).collect();
        v.sort();
        v.dedup();
        v
    }

    /// Unified invocation through the collection. Every call emits the same
    /// envelope shape; the payload never carries provider text or credentials.
    pub fn call(&self, id: &str, payload: &Value) -> CallResult {
        let mut env = Envelope::new(Kind::Event, EVENT_TARGET)
            .with("api", id)
            .with("schema", &API_SCHEMA.to_string());
        let mk = |outcome: CallOutcome, value: Value, env: Envelope| CallResult {
            outcome,
            value,
            envelope: env,
        };
        if is_reserved(id) {
            return mk(CallOutcome::Locked, Value::Null, env.with("result", "locked"));
        }
        let Some(entry) = self.apis.get(id) else {
            return mk(CallOutcome::Absent, Value::Null, env.with("result", "absent"));
        };
        if payload_size(payload) > MAX_PAYLOAD_BYTES {
            return mk(
                CallOutcome::PayloadTooLarge,
                Value::Null,
                env.with("result", "payload_too_large"),
            );
        }
        let value = (entry.handler)(payload);
        env = env
            .with("result", "ok")
            .with("provider", &entry.provider)
            .with("version", &entry.version);
        mk(CallOutcome::Ok, value, env)
    }

    /// Drop every API and overlay owned by one plugin (unload path).
    pub fn unregister_provider(&mut self, provider: &str) -> (usize, usize) {
        let before = self.apis.len();
        self.apis.retain(|_, e| e.provider != provider);
        let apis = before - self.apis.len();
        let mut layers = 0usize;
        for list in self.overlays.values_mut() {
            let n = list.len();
            list.retain(|l| l.provider != provider);
            layers += n - list.len();
        }
        self.overlays.retain(|_, v| !v.is_empty());
        (apis, layers)
    }

    /// Add a decorating layer on top of a target value. The target's base
    /// truth stays untouched; layers are merged by ascending priority.
    /// `map.seed` is the reference target for seed masking.
    pub fn register_overlay(
        &mut self,
        target: &str,
        layer_id: &str,
        provider: &str,
        priority: i32,
        payload: Value,
    ) -> OverlayResult {
        if !valid_id(target) || !valid_id(layer_id) || !valid_id(provider) {
            return OverlayResult::InvalidId;
        }
        if provider != HOST_PROVIDER && is_reserved(target) {
            return OverlayResult::ReservedTarget;
        }
        if payload_size(&payload) > MAX_PAYLOAD_BYTES {
            return OverlayResult::TooMany;
        }
        let total: usize = self.overlays.values().map(|v| v.len()).sum();
        if total >= MAX_OVERLAYS {
            return OverlayResult::TooMany;
        }
        let list = self.overlays.entry(target.to_string()).or_default();
        if list.iter().any(|l| l.layer_id == layer_id && l.provider == provider) {
            return OverlayResult::DuplicateLayer;
        }
        list.push(OverlayLayer {
            target: target.to_string(),
            layer_id: layer_id.to_string(),
            provider: provider.to_string(),
            priority,
            payload,
        });
        OverlayResult::Ok
    }

    pub fn overlay_count(&self, target: &str) -> usize {
        self.overlays.get(target).map(|v| v.len()).unwrap_or(0)
    }

    pub fn compose(&self, target: &str, base: &Value) -> ComposedView {
        let mut layers = self.overlays.get(target).cloned().unwrap_or_default();
        layers.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.layer_id.cmp(&b.layer_id)));
        let mut effective = match base {
            Value::Object(_) => base.clone(),
            other => json!({ "value": other.clone() }),
        };
        for layer in &layers {
            if let (Some(dst), Some(src)) = (effective.as_object_mut(), layer.payload.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
        }
        ComposedView {
            target: target.to_string(),
            base: base.clone(),
            layers,
            effective,
        }
    }
}

/// Developer-facing facade. A plugin gets one of these bound to its own id;
/// `expose` publishes into the shared collection, `ask` probes any id,
/// `invoke` calls any id, `cover` adds a masking layer.
pub struct PluginApi<'a> {
    registry: &'a mut ApiRegistry,
    plugin_id: String,
}

impl<'a> PluginApi<'a> {
    pub fn bind(registry: &'a mut ApiRegistry, plugin_id: &str) -> Option<Self> {
        if !valid_id(plugin_id) {
            return None;
        }
        Some(PluginApi { registry, plugin_id: plugin_id.to_string() })
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    pub fn qualified(&self, name: &str) -> String {
        format!("{}{}.{}", PLUGIN_PREFIX, self.plugin_id, name)
    }

    pub fn expose(
        &mut self,
        name: &str,
        version: &str,
        handler: ApiFn,
        capabilities: &[&str],
    ) -> (String, RegisterResult) {
        let id = self.qualified(name);
        let r = self.registry.register(&id, &self.plugin_id, version, handler, capabilities);
        (id, r)
    }

    pub fn ask(&self, id: &str) -> Probe {
        self.registry.probe(id, None)
    }
    pub fn ask_version(&self, id: &str, requirement: &str) -> Probe {
        self.registry.probe(id, Some(requirement))
    }
    pub fn invoke(&self, id: &str, payload: &Value) -> CallResult {
        self.registry.call(id, payload)
    }
    pub fn cover(
        &mut self,
        target: &str,
        layer_id: &str,
        priority: i32,
        payload: Value,
    ) -> OverlayResult {
        self.registry
            .register_overlay(target, layer_id, &self.plugin_id, priority, payload)
    }
    pub fn view(&self, target: &str, base: &Value) -> ComposedView {
        self.registry.compose(target, base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo(v: &Value) -> Value {
        v.clone()
    }
    fn doubled(v: &Value) -> Value {
        json!({ "n": v.get("n").and_then(Value::as_i64).unwrap_or(0) * 2 })
    }

    #[test]
    fn empty_registry_probes_absent() {
        let r = ApiRegistry::new();
        assert!(r.is_empty());
        assert_eq!(r.probe("plugin.a.x", None), Probe::Absent);
        assert!(!r.exists("plugin.a.x"));
        assert!(r.list("plugin.").is_empty());
    }

    #[test]
    fn open_by_default_any_id_outside_reserved_families() {
        let mut r = ApiRegistry::new();
        assert_eq!(r.register("seed.mask", "p1", "1.0.0", echo, &[]), RegisterResult::Ok);
        assert_eq!(r.register("map.seed.overlay", "p1", "1.2.0", doubled, &["map"]), RegisterResult::Ok);
        assert_eq!(r.register("plugin.p2.tools", "p2", "0.1.0", echo, &[]), RegisterResult::Ok);
        assert_eq!(r.len(), 3);
    }

    #[test]
    fn security_reserved_prefixes_are_locked_not_absent() {
        let mut r = ApiRegistry::new();
        for id in ["core.locked.settings", "core.secure.credentials", "core.locked.about"] {
            assert_eq!(r.probe(id, None), Probe::Locked);
            assert_eq!(r.register(id, "p1", "1.0.0", echo, &[]), RegisterResult::Reserved);
        }
        assert_eq!(r.probe("core.locked.new_thing", None), Probe::Locked);
        assert_eq!(r.call("core.locked.settings", &json!({})).outcome, CallOutcome::Locked);
    }

    #[test]
    fn host_may_register_in_reserved_families() {
        let mut r = ApiRegistry::new();
        assert_eq!(
            r.register("core.secure.credentials", HOST_PROVIDER, "1.0.0", echo, &["credential"]),
            RegisterResult::Ok
        );
        assert_eq!(r.probe("core.secure.credentials", None), Probe::Locked);
    }

    #[test]
    fn sensitive_capabilities_are_withheld_from_plugins() {
        let mut r = ApiRegistry::new();
        assert_eq!(
            r.register("x.tool", "p1", "1.0.0", echo, &["file_delete"]),
            RegisterResult::Sensitive
        );
        assert_eq!(
            r.register("x.tool", HOST_PROVIDER, "1.0.0", echo, &["file_delete"]),
            RegisterResult::Ok
        );
        assert_eq!(SENSITIVE_CAPABILITIES.len(), 5);
    }

    #[test]
    fn duplicate_id_and_bad_inputs_are_rejected() {
        let mut r = ApiRegistry::new();
        assert_eq!(r.register("a.b", "p1", "1.0.0", echo, &[]), RegisterResult::Ok);
        assert_eq!(r.register("a.b", "p2", "1.0.0", echo, &[]), RegisterResult::Duplicate);
        assert_eq!(r.register("a.b", "p1", "not-semver", echo, &[]), RegisterResult::InvalidVersion);
        assert_eq!(r.register("", "p1", "1.0.0", echo, &[]), RegisterResult::InvalidId);
        assert_eq!(r.register("a../b", "p1", "1.0.0", echo, &[]), RegisterResult::InvalidId);
        assert_eq!(r.register("a b", "p1", "1.0.0", echo, &[]), RegisterResult::InvalidId);
    }

    #[test]
    fn semver_requirement_probing() {
        let mut r = ApiRegistry::new();
        r.register("a.b", "p1", "1.4.2", echo, &[]);
        assert_eq!(r.probe("a.b", Some("^1.0")), Probe::Present);
        assert_eq!(r.probe("a.b", Some(">=2.0")), Probe::VersionMismatch);
        assert_eq!(r.probe("a.b", Some("bad req")), Probe::VersionMismatch);
        assert_eq!(r.probe("missing", Some("^1.0")), Probe::Absent);
        assert!(Probe::Present.is_available());
        assert!(!Probe::Locked.is_available());
    }

    #[test]
    fn unified_call_returns_value_and_envelope_codes_only() {
        let mut r = ApiRegistry::new();
        r.register("math.double", "p1", "1.0.0", doubled, &["math"]);
        let out = r.call("math.double", &json!({ "n": 21 }));
        assert_eq!(out.outcome, CallOutcome::Ok);
        assert_eq!(out.value, json!({ "n": 42 }));
        assert_eq!(out.envelope.kind.code(), "Event");
        assert_eq!(out.envelope.target, EVENT_TARGET);
        assert_eq!(out.envelope.payload.get("api").and_then(Value::as_str), Some("math.double"));
        assert_eq!(out.envelope.payload.get("result").and_then(Value::as_str), Some("ok"));
        assert_eq!(out.envelope.payload.get("provider").and_then(Value::as_str), Some("p1"));
    }

    #[test]
    fn call_outcomes_are_explicit() {
        let mut r = ApiRegistry::new();
        assert_eq!(r.call("nope", &json!({})).outcome, CallOutcome::Absent);
        r.register("big", "p1", "1.0.0", echo, &[]);
        let huge = json!({ "s": "x".repeat(MAX_PAYLOAD_BYTES + 1) });
        assert_eq!(r.call("big", &huge).outcome, CallOutcome::PayloadTooLarge);
        assert_eq!(
            r.call("core.locked.settings", &json!({})).outcome,
            CallOutcome::Locked
        );
    }

    #[test]
    fn describe_and_list_and_providers() {
        let mut r = ApiRegistry::new();
        r.register("plugin.p1.one", "p1", "1.0.0", echo, &["seed", "map"]);
        r.register("plugin.p2.two", "p2", "2.0.0", doubled, &[]);
        let d = r.describe("plugin.p1.one").unwrap();
        assert_eq!(d.provider, "p1");
        assert_eq!(d.version, "1.0.0");
        assert_eq!(d.capabilities, vec!["seed", "map"]);
        assert_eq!(d.symbol, "kcu_api_plugin_p1_one");
        assert_eq!(r.list("plugin.p1."), vec!["plugin.p1.one"]);
        assert_eq!(r.providers(), vec!["p1", "p2"]);
        assert!(r.describe("missing").is_none());
    }

    #[test]
    fn seed_overlay_composes_without_rewriting_base() {
        let mut r = ApiRegistry::new();
        let base = json!({ "seed": 12345, "label": "origin" });
        assert_eq!(
            r.register_overlay(SEED_TARGET, "mask_a", "p1", 10, json!({ "label": "masked" })),
            OverlayResult::Ok
        );
        assert_eq!(
            r.register_overlay(SEED_TARGET, "mask_b", "p2", 20, json!({ "seed": -1, "tint": "orange" })),
            OverlayResult::Ok
        );
        assert_eq!(r.overlay_count(SEED_TARGET), 2);
        let v = r.compose(SEED_TARGET, &base);
        assert_eq!(v.base, base, "base truth must never be rewritten");
        assert_eq!(v.layers.len(), 2);
        assert_eq!(v.layers[0].layer_id, "mask_a");
        assert_eq!(v.layers[1].layer_id, "mask_b");
        assert_eq!(v.effective.get("label").and_then(Value::as_str), Some("masked"));
        assert_eq!(v.effective.get("seed").and_then(Value::as_i64), Some(-1));
        assert_eq!(v.effective.get("tint").and_then(Value::as_str), Some("orange"));
        assert_eq!(base.get("seed").and_then(Value::as_i64), Some(12345));
    }

    #[test]
    fn overlay_priority_and_reserved_target_and_duplicate() {
        let mut r = ApiRegistry::new();
        r.register_overlay(SEED_TARGET, "low", "p1", 100, json!({ "v": "low" }));
        r.register_overlay(SEED_TARGET, "high", "p1", -10, json!({ "v": "high" }));
        let v = r.compose(SEED_TARGET, &json!({}));
        assert_eq!(v.layers[0].layer_id, "high");
        assert_eq!(v.effective.get("v").and_then(Value::as_str), Some("low"));
        assert_eq!(
            r.register_overlay(SEED_TARGET, "low", "p1", 1, json!({})),
            OverlayResult::DuplicateLayer
        );
        assert_eq!(
            r.register_overlay("core.locked.settings", "x", "p1", 1, json!({})),
            OverlayResult::ReservedTarget
        );
    }

    #[test]
    fn non_object_base_is_wrapped_not_lost() {
        let mut r = ApiRegistry::new();
        r.register_overlay(SEED_TARGET, "m", "p1", 0, json!({ "extra": true }));
        let v = r.compose(SEED_TARGET, &json!(777));
        assert_eq!(v.base, json!(777));
        assert_eq!(v.effective.get("value").and_then(Value::as_i64), Some(777));
        assert_eq!(v.effective.get("extra").and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn unregister_provider_drops_apis_and_layers() {
        let mut r = ApiRegistry::new();
        r.register("plugin.p1.a", "p1", "1.0.0", echo, &[]);
        r.register("plugin.p2.b", "p2", "1.0.0", echo, &[]);
        r.register_overlay(SEED_TARGET, "l1", "p1", 0, json!({}));
        r.register_overlay(SEED_TARGET, "l2", "p2", 0, json!({}));
        assert_eq!(r.unregister_provider("p1"), (1, 1));
        assert_eq!(r.len(), 1);
        assert_eq!(r.overlay_count(SEED_TARGET), 1);
        assert_eq!(r.probe("plugin.p1.a", None), Probe::Absent);
    }

    #[test]
    fn developer_facade_expose_ask_invoke_cover() {
        let mut r = ApiRegistry::new();
        {
            let mut a = PluginApi::bind(&mut r, "alpha").unwrap();
            let (id, res) = a.expose("double", "1.0.0", doubled, &["math"]);
            assert_eq!(id, "plugin.alpha.double");
            assert!(res.accepted());
            assert_eq!(a.ask("plugin.alpha.double"), Probe::Present);
            assert_eq!(a.ask_version("plugin.alpha.double", "^1"), Probe::Present);
            assert_eq!(a.ask("plugin.beta.missing"), Probe::Absent);
            assert_eq!(a.ask("core.locked.settings"), Probe::Locked);
            assert_eq!(a.cover(SEED_TARGET, "veil", 5, json!({ "label": "veiled" })), OverlayResult::Ok);
        }
        {
            let b = PluginApi::bind(&mut r, "beta").unwrap();
            let out = b.invoke("plugin.alpha.double", &json!({ "n": 5 }));
            assert_eq!(out.outcome, CallOutcome::Ok);
            assert_eq!(out.value, json!({ "n": 10 }));
            let v = b.view(SEED_TARGET, &json!({ "seed": 9, "label": "raw" }));
            assert_eq!(v.base.get("seed").and_then(Value::as_i64), Some(9));
            assert_eq!(v.effective.get("label").and_then(Value::as_str), Some("veiled"));
        }
        assert_eq!(r.providers(), vec!["alpha"]);
    }

    #[test]
    fn facade_rejects_bad_plugin_id() {
        let mut r = ApiRegistry::new();
        assert!(PluginApi::bind(&mut r, "has space").is_none());
        assert!(PluginApi::bind(&mut r, "").is_none());
    }

    #[test]
    fn result_codes_are_stable_ascii() {
        assert_eq!(RegisterResult::Reserved.code(), "reserved");
        assert_eq!(OverlayResult::DuplicateLayer.code(), "duplicate_layer");
        assert_eq!(Probe::VersionMismatch.code(), "version_mismatch");
        assert_eq!(CallOutcome::PayloadTooLarge.code(), "payload_too_large");
        assert_eq!(API_SCHEMA, 1);
        assert_eq!(HOST_ONLY_APIS.len(), 3);
        assert_eq!(RESERVED_PREFIXES.len(), 2);
    }

    #[test]
    fn caps_are_bounded() {
        let mut r = ApiRegistry::new();
        let caps: Vec<&str> = (0..MAX_CAPABILITIES + 1).map(|_| "x").collect();
        assert_eq!(r.register("a.b", "p", "1.0.0", echo, &caps), RegisterResult::InvalidId);
    }
}
