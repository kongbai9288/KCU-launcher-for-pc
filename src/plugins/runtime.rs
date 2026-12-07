//! 102: unified plugin runtime.
//!
//! One object owns every subsystem from 101 and 102. A plugin binds to a
//! `PluginCtx` that carries its identity, so it cannot forge `from` fields.
//! All cross-plugin traffic goes through `invoke` / `send`, which apply
//! blacklists, quotas and the code-only audit trail in one place.
use crate::core::envelope::{Envelope, Kind};
use crate::plugins::api_registry::{
    ApiRegistry, EVENT_TARGET, HOST_PROVIDER, Probe, RegisterResult,
};
use crate::plugins::bus::{MessageBus, PluginMessage, SendOutcome};
use crate::plugins::host_bridge::{HostBridge, HOST_VERSION};
use crate::plugins::i18n::{I18nResult, PluginI18n, Translation};
use crate::plugins::models::{
    fallback_for, ModelFn, ModelOutcome, ModelResultCode, ModelState, ModelRegistry, MODEL_SLOTS,
    PENDING_MODEL,
};
use crate::plugins::own_registry::{OwnRegistry, OwnResult};
use crate::plugins::util::{is_withheld, valid_id, CLI_SENDER, HOST_SENDER};
use crate::plugins::window_overlay::{
    WindowOverlayRegistry, WindowResult, WindowView,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct RuntimeCall {
    pub code: String,
    pub value: Value,
    pub envelope: Option<Envelope>,
}

fn api_envelope(id: &str, result: &str, provider: Option<&str>, state: Option<&str>) -> Envelope {
    let mut e = Envelope::new(Kind::Event, EVENT_TARGET)
        .with("api", id)
        .with("result", result);
    if let Some(p) = provider {
        e = e.with("provider", p);
    }
    if let Some(s) = state {
        e = e.with("state", s);
    }
    e
}

#[derive(Debug, Clone)]
pub struct PluginRuntime {
    pub apis: ApiRegistry,
    pub bus: MessageBus,
    pub own: OwnRegistry,
    pub windows: WindowOverlayRegistry,
    pub i18n: PluginI18n,
    pub host: HostBridge,
    pub models: ModelRegistry,
    dependencies: BTreeMap<String, BTreeSet<String>>,
}

impl Default for PluginRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginRuntime {
    pub fn new() -> Self {
        let mut apis = ApiRegistry::new();
        HostBridge::install(&mut apis);
        // Special model slots also live in the unified collection so that
        // `probe` / `list-apis` can see them before any model is installed.
        for slot in MODEL_SLOTS {
            if let Some(h) = fallback_for(slot) {
                let _ = apis.register(slot, HOST_PROVIDER, HOST_VERSION, h, &[]);
            }
        }
        PluginRuntime {
            apis,
            bus: MessageBus::new(),
            own: OwnRegistry::new(),
            windows: WindowOverlayRegistry::new(),
            i18n: PluginI18n::new(),
            host: HostBridge::new(),
            models: ModelRegistry::new(),
            dependencies: BTreeMap::new(),
        }
    }

    pub fn bind(&mut self, plugin_id: &str) -> Option<PluginCtx<'_>> {
        if !valid_id(plugin_id) || plugin_id == HOST_SENDER || plugin_id == CLI_SENDER {
            return None;
        }
        Some(PluginCtx {
            runtime: self,
            id: plugin_id.to_string(),
        })
    }

    /// Host-only: grant one vendored capability to a plugin.
    pub fn grant(&mut self, plugin: &str, api: &str) -> bool {
        self.host.grant(plugin, api)
    }

    pub fn global_deny(&mut self, who: &str) -> bool {
        self.bus.global_deny(who)
    }

    pub fn depends_on(&mut self, plugin: &str, api: &str) {
        self.dependencies
            .entry(plugin.to_string())
            .or_default()
            .insert(api.to_string());
    }

    pub fn ready(&self, plugin: &str) -> bool {
        self.dependencies
            .get(plugin)
            .map(|set| set.iter().all(|id| self.apis.probe(id, None) == Probe::Present))
            .unwrap_or(true)
    }

    pub fn dependencies_of(&self, plugin: &str) -> Vec<String> {
        self.dependencies
            .get(plugin)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Unified invocation. Model slots resolve through the model registry;
    /// host capabilities require a grant; ordinary APIs go to the 101
    /// collection. Every path is gated by blacklist and quota first.
    pub fn invoke(&mut self, from: &str, id: &str, payload: &Value) -> RuntimeCall {
        let provider = self.apis.describe(id).map(|d| d.provider);
        if from != HOST_SENDER && from != CLI_SENDER {
            if let Some(p) = provider.as_deref() {
                if self.bus.is_blocked(from, p) {
                    return RuntimeCall {
                        code: "blocked".to_string(),
                        value: json!({ "error": "blocked" }),
                        envelope: Some(api_envelope(id, "blocked", None, None)),
                    };
                }
            }
            if !self.bus.take(from) {
                return RuntimeCall {
                    code: "quota_exhausted".to_string(),
                    value: json!({ "error": "quota_exhausted" }),
                    envelope: Some(api_envelope(id, "quota_exhausted", None, None)),
                };
            }
        }
        if MODEL_SLOTS.contains(&id) {
            let out: ModelOutcome = self.models.invoke(id, payload);
            let state = if out.state == ModelState::Ready { "ready_model" } else { PENDING_MODEL };
            return RuntimeCall {
                code: "ok".to_string(),
                value: out.value,
                envelope: Some(api_envelope(id, "ok", out.provider.as_deref(), Some(state))),
            };
        }
        if id.starts_with(crate::plugins::host_bridge::HOST_PREFIX) {
            let call = self.host.call(&self.apis, from, id, payload);
            return RuntimeCall {
                code: call.code,
                value: call.value,
                envelope: call.envelope,
            };
        }
        let out = self.apis.call(id, payload);
        RuntimeCall {
            code: out.outcome.code().to_string(),
            value: out.value,
            envelope: Some(out.envelope),
        }
    }

    pub fn read_shared(&self, owner: &str, key: &str) -> Option<&Value> {
        self.own.read_shared(owner, key)
    }

    pub fn dump(&self) -> Value {
        json!({
            "apis": self.apis.list(""),
            "host": self.host.snapshot(),
            "bus": self.bus.snapshot(),
            "own": self.own.snapshot(),
            "windows": self.windows.snapshot(),
            "i18n": self.i18n.snapshot(),
            "models": self.models.snapshot(),
            "dependencies": self.dependencies.len(),
            "audit": self.bus.audit(),
        })
    }

    pub fn unload(&mut self, plugin: &str) {
        self.bus.unload(plugin);
        self.own.unload(plugin);
        self.windows.unload(plugin);
        self.i18n.unload(plugin);
        self.models.unload(plugin);
        self.apis.unregister_provider(plugin);
        self.host.revoke_all(plugin);
        self.dependencies.remove(plugin);
    }
}

/// Developer-facing facade bound to one plugin id.
pub struct PluginCtx<'a> {
    runtime: &'a mut PluginRuntime,
    id: String,
}

impl<'a> PluginCtx<'a> {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn qualified(&self, name: &str) -> String {
        format!("plugin.{}.{}", self.id, name)
    }

    pub fn expose(
        &mut self,
        name: &str,
        version: &str,
        handler: crate::plugins::api_registry::ApiFn,
        capabilities: &[&str],
    ) -> (String, RegisterResult) {
        let id = self.qualified(name);
        if is_withheld(&id) {
            return (id, RegisterResult::Reserved);
        }
        let r = self
            .runtime
            .apis
            .register(&id, &self.id, version, handler, capabilities);
        (id, r)
    }

    pub fn ask(&self, id: &str) -> Probe {
        if MODEL_SLOTS.contains(&id) {
            return Probe::Present;
        }
        self.runtime.apis.probe(id, None)
    }

    pub fn ask_version(&self, id: &str, requirement: &str) -> Probe {
        self.runtime.apis.probe(id, Some(requirement))
    }

    pub fn invoke(&mut self, id: &str, payload: &Value) -> RuntimeCall {
        let me = self.id.clone();
        self.runtime.invoke(&me, id, payload)
    }

    pub fn call_host(&mut self, api: &str, payload: &Value) -> RuntimeCall {
        self.invoke(api, payload)
    }

    pub fn register_model(
        &mut self,
        slot: &str,
        version: &str,
        priority: i32,
        handler: ModelFn,
    ) -> ModelResultCode {
        self.runtime
            .models
            .register(slot, &self.id, version, priority, handler)
    }

    pub fn model(&mut self, slot: &str, payload: &Value) -> RuntimeCall {
        self.invoke(slot, payload)
    }

    pub fn model_state(&self, slot: &str) -> ModelState {
        self.runtime.models.state(slot)
    }

    pub fn send(&mut self, to: &str, payload: &Value) -> SendOutcome {
        let me = self.id.clone();
        self.runtime.bus.send(&me, to, payload)
    }

    pub fn send_dedup(&mut self, to: &str, payload: &Value, key: &str) -> SendOutcome {
        let me = self.id.clone();
        self.runtime.bus.send_dedup(&me, to, payload, key)
    }

    pub fn broadcast(&mut self, topic: &str, payload: &Value) -> Vec<(String, SendOutcome)> {
        let me = self.id.clone();
        self.runtime.bus.broadcast(&me, topic, payload)
    }

    pub fn subscribe(&mut self, topic: &str) -> bool {
        let me = self.id.clone();
        self.runtime.bus.subscribe(&me, topic)
    }

    pub fn poll(&self) -> Vec<PluginMessage> {
        self.runtime.bus.poll(&self.id)
    }

    pub fn drain(&mut self) -> Vec<PluginMessage> {
        let me = self.id.clone();
        self.runtime.bus.drain(&me)
    }

    /// Directed reply to the sender of the most recent inbound message.
    pub fn reply(&mut self, payload: &Value) -> Option<SendOutcome> {
        let from = self.runtime.bus.poll(&self.id).last().map(|m| m.from.clone())?;
        let me = self.id.clone();
        Some(self.runtime.bus.send(&me, &from, payload))
    }

    pub fn deny(&mut self, who: &str) -> bool {
        let me = self.id.clone();
        self.runtime.bus.deny(&me, who)
    }

    pub fn allow(&mut self, who: &str) -> bool {
        let me = self.id.clone();
        self.runtime.bus.allow(&me, who)
    }

    pub fn set_alias(&mut self, alias: &str, target: &str) -> bool {
        let me = self.id.clone();
        self.runtime.bus.set_alias(&me, alias, target)
    }

    pub fn own_set(&mut self, key: &str, value: Value) -> OwnResult {
        let me = self.id.clone();
        self.runtime.own.set(&me, key, value)
    }

    pub fn own_get(&self, key: &str) -> Option<Value> {
        self.runtime.own.get(&self.id, key).cloned()
    }

    pub fn own_keys(&self) -> Vec<String> {
        self.runtime.own.keys(&self.id)
    }

    pub fn publish_key(&mut self, key: &str) -> OwnResult {
        let me = self.id.clone();
        self.runtime.own.publish(&me, key)
    }

    pub fn read_shared(&self, owner: &str, key: &str) -> Option<Value> {
        self.runtime.own.read_shared(owner, key).cloned()
    }

    pub fn cover_window(
        &mut self,
        window: &str,
        layer_id: &str,
        z: i32,
        rect: [i32; 4],
        opacity: u8,
        click_through: bool,
        payload: Value,
    ) -> WindowResult {
        let me = self.id.clone();
        self.runtime
            .windows
            .add(window, layer_id, &me, z, rect, opacity, click_through, payload)
    }

    pub fn window_view(&self, window: &str) -> WindowView {
        self.runtime.windows.compose(window)
    }

    pub fn cover_seed(
        &mut self,
        target: &str,
        layer_id: &str,
        priority: i32,
        payload: Value,
    ) -> crate::plugins::api_registry::OverlayResult {
        let me = self.id.clone();
        self.runtime
            .apis
            .register_overlay(target, layer_id, &me, priority, payload)
    }

    pub fn view_seed(
        &self,
        target: &str,
        base: &Value,
    ) -> crate::plugins::api_registry::ComposedView {
        self.runtime.apis.compose(target, base)
    }

    pub fn i18n_register(&mut self, locale: &str, entries: &BTreeMap<String, String>) -> I18nResult {
        let me = self.id.clone();
        self.runtime.i18n.register_pack(&me, locale, entries)
    }

    pub fn t(&self, locale: &str, key: &str) -> Translation {
        self.runtime.i18n.translate(locale, key)
    }

    pub fn depends_on(&mut self, api: &str) {
        let me = self.id.clone();
        self.runtime.depends_on(&me, api);
    }

    pub fn ready(&self) -> bool {
        self.runtime.ready(&self.id)
    }

    pub fn dump(&self) -> Value {
        self.runtime.dump()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::models::{SLOT_RANK, SLOT_TRANSLATE};

    fn echo(v: &Value) -> Value {
        v.clone()
    }
    fn real_model(v: &Value) -> Value {
        json!({ "ok": true, "input": v.clone(), "state": "ready_model" })
    }

    #[test]
    fn new_runtime_installs_host_apis_and_both_model_slots() {
        let r = PluginRuntime::new();
        for id in crate::plugins::host_bridge::host_api_ids() {
            assert!(r.apis.exists(id));
        }
        assert!(r.apis.exists(SLOT_TRANSLATE));
        assert!(r.apis.exists(SLOT_RANK));
        assert_eq!(r.models.state(SLOT_TRANSLATE), ModelState::Pending);
    }

    #[test]
    fn cross_plugin_expose_ask_invoke_and_reply() {
        let mut r = PluginRuntime::new();
        {
            let mut alpha = r.bind("alpha").unwrap();
            let (id, res) = alpha.expose("double", "1.0.0", echo, &[]);
            assert_eq!(id, "plugin.alpha.double");
            assert!(res.accepted());
            assert_eq!(alpha.ask("plugin.alpha.double"), Probe::Present);
            assert_eq!(alpha.ask(SLOT_RANK), Probe::Present);
            assert_eq!(alpha.ask("core.locked.settings"), Probe::Locked);
        }
        {
            let mut beta = r.bind("beta").unwrap();
            let out = beta.invoke("plugin.alpha.double", &json!({"n": 3}));
            assert_eq!(out.code, "ok");
            assert_eq!(out.value, json!({"n": 3}));
            assert_eq!(beta.send("alpha", &json!({"hi": 1})), SendOutcome::Delivered);
            assert_eq!(beta.send_dedup("alpha", &json!({"hi": 1}), "k1"), SendOutcome::Delivered);
            assert_eq!(beta.send_dedup("alpha", &json!({"hi": 1}), "k1"), SendOutcome::Duplicate);
        }
        {
            let mut alpha = r.bind("alpha").unwrap();
            assert_eq!(alpha.poll().len(), 2);
            assert_eq!(alpha.reply(&json!({"back": true})), Some(SendOutcome::Delivered));
        }
        let msgs = r.bus.poll("beta");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].from, "alpha");
    }

    #[test]
    fn host_capability_requires_grant_and_uuid_works_end_to_end() {
        let mut r = PluginRuntime::new();
        {
            let mut p = r.bind("alpha").unwrap();
            let denied = p.call_host("host.uuid.v5", &json!({"name": "seed"}));
            assert_eq!(denied.code, "permission_denied");
        }
        assert!(r.grant("alpha", "host.uuid.v5"));
        let out = {
            let mut p = r.bind("alpha").unwrap();
            p.call_host("host.uuid.v5", &json!({"name": "seed"}))
        };
        assert_eq!(out.code, "ok");
        assert_eq!(out.value["uuid"], crate::core::envelope::derive_id("seed"));
    }

    #[test]
    fn blacklist_and_quota_gate_unified_invocation() {
        let mut r = PluginRuntime::new();
        {
            let mut alpha = r.bind("alpha").unwrap();
            alpha.expose("tool", "1.0.0", echo, &[]);
        }
        {
            let mut beta = r.bind("beta").unwrap();
            beta.expose("tool2", "1.0.0", echo, &[]);
            beta.deny("alpha");
        }
        {
            let mut alpha = r.bind("alpha").unwrap();
            let out = alpha.invoke("plugin.beta.tool2", &json!({}));
            assert_eq!(out.code, "blocked");
        }
        let mut r2 = PluginRuntime::new();
        {
            let mut alpha = r2.bind("alpha").unwrap();
            alpha.expose("tool", "1.0.0", echo, &[]);
        }
        r2.bus.set_quota("beta", 1);
        {
            let mut beta = r2.bind("beta").unwrap();
            assert_eq!(beta.invoke("plugin.alpha.tool", &json!({})).code, "ok");
            assert_eq!(beta.invoke("plugin.alpha.tool", &json!({})).code, "quota_exhausted");
        }
    }

    #[test]
    fn model_slot_goes_pending_then_ready_after_plugin_registration() {
        let mut r = PluginRuntime::new();
        {
            let mut p = r.bind("translator").unwrap();
            let pending = p.model(SLOT_TRANSLATE, &json!({"text": "hello"}));
            assert_eq!(pending.value["state"], PENDING_MODEL);
            assert!(pending.value["translation"].is_null());
            assert_eq!(p.model_state(SLOT_TRANSLATE), ModelState::Pending);
            assert_eq!(p.register_model(SLOT_TRANSLATE, "1.0.0", 50, real_model), ModelResultCode::Ok);
        }
        {
            let mut p = r.bind("translator").unwrap();
            assert_eq!(p.model_state(SLOT_TRANSLATE), ModelState::Ready);
            let out = p.model(SLOT_TRANSLATE, &json!({"text": "hello"}));
            assert_eq!(out.value["state"], "ready_model");
            assert_eq!(out.envelope.unwrap().payload.get("state").and_then(Value::as_str), Some("ready_model"));
        }
    }

    #[test]
    fn own_registry_window_seed_i18n_and_readiness_in_one_context() {
        let mut r = PluginRuntime::new();
        let mut pack = BTreeMap::new();
        pack.insert("plugin.alpha.title".to_string(), "Title".to_string());
        {
            let mut a = r.bind("alpha").unwrap();
            assert_eq!(a.own_set("state", json!({"v": 1})), OwnResult::Ok);
            assert_eq!(a.publish_key("state"), OwnResult::Ok);
            assert_eq!(a.cover_window("host.main", "veil", 10, [0, 0, 100, 50], 60, true, json!({})), WindowResult::Ok);
            assert_eq!(a.cover_seed("map.seed", "mask", 5, json!({"label": "hidden"})).code(), "ok");
            assert_eq!(a.i18n_register("en-US", &pack), I18nResult::Ok);
            assert_eq!(a.t("en-US", "plugin.alpha.title").text, "Title");
            a.depends_on("plugin.alpha.tool");
            assert!(!a.ready());
            a.expose("tool", "1.0.0", echo, &[]);
            assert!(a.ready());
        }
        {
            let b = r.bind("beta").unwrap();
            assert_eq!(b.read_shared("alpha", "state"), Some(json!({"v": 1})));
            assert_eq!(b.window_view("host.main").top, Some("veil".to_string()));
            assert_eq!(b.view_seed("map.seed", &json!({"seed": 9})).effective["label"], "hidden");
        }
        let dump = r.dump();
        assert!(dump["apis"].as_array().unwrap().len() >= 7);
        assert_eq!(dump["models"]["slots"].as_array().map(|v| v.len()), Some(2));
    }

    #[test]
    fn expose_stays_inside_the_plugins_own_namespace() {
        let mut r = PluginRuntime::new();
        {
            let mut q = r.bind("gamma").unwrap();
            let (id, res) = q.expose("tool", "1.0.0", echo, &[]);
            assert_eq!(id, "plugin.gamma.tool");
            assert!(res.accepted());
            assert_eq!(q.qualified("host.uuid.v5"), "plugin.gamma.host.uuid.v5");
        }
        // A hand-written host.* id can be listed, but unified invocation
        // routes it through the grant-gated bridge, never to a plugin handler.
        let r2 = PluginRuntime::new();
        assert_eq!(r2.apis.probe("host.uuid.v5", None), Probe::Present);
        let mut rt = PluginRuntime::new();
        let out = rt.invoke("gamma", "host.fake.evil", &json!({}));
        assert_eq!(out.code, "unknown_host_api");
        assert_eq!(RegisterResult::Reserved.code(), "reserved");
    }

    #[test]
    fn unload_removes_every_trace_of_a_plugin() {
        let mut r = PluginRuntime::new();
        {
            let mut a = r.bind("alpha").unwrap();
            a.expose("tool", "1.0.0", echo, &[]);
            a.own_set("k", json!(1));
            a.cover_window("host.main", "veil", 0, [0, 0, 10, 10], 50, true, json!({}));
            a.register_model(SLOT_RANK, "1.0.0", 1, real_model);
            a.deny("beta");
        }
        r.grant("alpha", "host.uuid.v5");
        r.unload("alpha");
        assert_eq!(r.apis.probe("plugin.alpha.tool", None), Probe::Absent);
        assert_eq!(r.own.owner_count(), 0);
        assert_eq!(r.windows.count("host.main"), 0);
        assert_eq!(r.models.state(SLOT_RANK), ModelState::Pending);
        assert!(r.host.granted("alpha").is_empty());
        assert!(r.dependencies_of("alpha").is_empty());
    }

    #[test]
    fn bind_rejects_reserved_identities_and_bad_ids() {
        let mut r = PluginRuntime::new();
        assert!(r.bind(HOST_SENDER).is_none());
        assert!(r.bind(CLI_SENDER).is_none());
        assert!(r.bind("has space").is_none());
        assert!(r.bind("alpha").is_some());
    }
}
