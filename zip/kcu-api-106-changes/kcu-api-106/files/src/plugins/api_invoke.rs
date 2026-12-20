//! 106: unified API invocation pipeline.
//!
//! One request shape, one response shape and one handler registry for every
//! catalogue entry. Handlers here are pure in-memory functions: no filesystem,
//! no network, no process spawn. Stateful operations (confirmations,
//! certification, deletion) stay inside `SecureRuntime` and are routed there
//! before the registry is consulted.
use crate::plugins::api_catalog::{
    all_apis, count, domains, spec, validate_apis, ApiTier,
};
use crate::plugins::api_docs::{describe, doc_count, validate_docs, API_DOC_VERSION};
use crate::plugins::cli::CLI_COMMANDS;
use crate::plugins::manifest::{
    parse_rank_request, parse_translate_request, pending_rank, pending_translate,
};
use crate::plugins::models::MODEL_SLOTS;
use crate::plugins::util::{payload_size, MAX_PAYLOAD_BYTES};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Response fields present on every `invoke` result.
pub const RESPONSE_FIELDS: &[&str] = &[
    "ok", "allowed", "code", "decision", "api", "tier", "request_id", "audit_seq", "result",
];
pub const MAX_PARAMS_BYTES: usize = MAX_PAYLOAD_BYTES;
pub const BUILTIN_MIN: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct ApiCall {
    pub api: String,
    pub actor: String,
    pub target: String,
    pub transport: String,
    pub params: Value,
}

impl ApiCall {
    pub fn param_str(&self, key: &str) -> Option<&str> {
        self.params.get(key).and_then(Value::as_str)
    }
    pub fn param_bool(&self, key: &str) -> Option<bool> {
        self.params.get(key).and_then(Value::as_bool)
    }
    pub fn param_u64(&self, key: &str) -> Option<u64> {
        self.params.get(key).and_then(Value::as_u64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvokeError {
    BadParams,
    InvalidTarget,
    OutOfRange,
    Unavailable,
}

impl InvokeError {
    pub fn code(&self) -> &'static str {
        match self {
            InvokeError::BadParams => "bad_params",
            InvokeError::InvalidTarget => "invalid_target",
            InvokeError::OutOfRange => "out_of_range",
            InvokeError::Unavailable => "unavailable",
        }
    }
}

pub type ApiHandler = fn(&ApiCall) -> Result<Value, InvokeError>;

#[derive(Clone)]
pub struct HandlerRegistry {
    handlers: BTreeMap<&'static str, ApiHandler>,
}

impl Default for HandlerRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl HandlerRegistry {
    pub fn new() -> Self {
        Self { handlers: BTreeMap::new() }
    }

    /// Register a handler for an existing catalogue id. Unknown ids are
    /// rejected so the registry can never grow a handler outside the catalogue.
    pub fn register(&mut self, id: &'static str, handler: ApiHandler) -> bool {
        if spec(id).is_none() {
            return false;
        }
        self.handlers.insert(id, handler);
        true
    }

    pub fn contains(&self, id: &str) -> bool {
        self.handlers.contains_key(id)
    }

    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.handlers.keys().copied().collect()
    }

    pub fn handler(&self, id: &str) -> Option<ApiHandler> {
        self.handlers.get(id).copied()
    }

    /// Dispatch one already-authorized call. Missing handlers are reported
    /// honestly as `not_implemented` instead of fabricating a success.
    pub fn dispatch(&self, call: &ApiCall) -> Value {
        match self.handlers.get(call.api.as_str()) {
            Some(handler) => match handler(call) {
                Ok(v) => json!({ "ok": true, "code": "ok", "result": v }),
                Err(e) => json!({ "ok": false, "code": e.code(), "result": Value::Null }),
            },
            None => json!({ "ok": false, "code": "not_implemented", "result": Value::Null }),
        }
    }

    /// Registry of deterministic, side-effect-free launcher APIs.
    pub fn builtin() -> Self {
        let mut r = Self::new();
        r.register("launcher.boot.read_build_info", h_build_info);
        r.register("launcher.boot.health_probe", h_health_probe);
        r.register("launcher.boot.read_state", h_boot_state);
        r.register("launcher.boot.select_mode", h_select_mode);
        r.register("security.policy.read", h_security_policy);
        r.register("route.table.read", h_route_table);
        r.register("route.table.resolve", h_route_resolve);
        r.register("route.tier.query", h_tier_query);
        r.register("route.outer.query", h_outer_query);
        r.register("cli.command.list", h_cli_commands);
        r.register("model.slot.list", h_model_slots);
        r.register("model.translate.invoke", h_translate);
        r.register("model.rank.invoke", h_rank);
        r.register("diagnostics.health.read", h_diag_health);
        r.register("settings.validate", h_settings_validate);
        r.register("storage.path.validate", h_path_validate);
        r.register("popup.state.read", h_popup_state);
        r
    }
}

fn h_build_info(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({
        "name": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "api_version": API_DOC_VERSION,
        "tiers": ["outer", "inner", "core"],
        "response_fields": RESPONSE_FIELDS,
    }))
}

fn h_health_probe(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({
        "healthy": validate_apis().is_ok() && validate_docs().is_ok(),
        "apis": count(),
        "domains": domains().len(),
        "docs": doc_count(),
        "catalog_valid": validate_apis().is_ok(),
        "docs_valid": validate_docs().is_ok(),
    }))
}

fn h_boot_state(call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({ "state": "ready", "mode": "normal", "target": call.target }))
}

fn h_select_mode(call: &ApiCall) -> Result<Value, InvokeError> {
    let mode = call.param_str("mode").unwrap_or("normal");
    match mode {
        "normal" | "installer" | "safe" => Ok(json!({ "mode": mode })),
        _ => Err(InvokeError::BadParams),
    }
}

fn h_security_policy(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({
        "rules": [
            "delete_needs_user_confirm",
            "plugin_cannot_confirm",
            "plugin_cannot_manage_itself",
            "token_file_direct_read_denied",
            "credential_abstract_local_only",
            "inner_requires_owner_certification",
        ],
        "transports_local_only": ["in_process", "own_local_broker"],
        "transports_denied": ["remote", "external_tool", "subprocess", "url"],
    }))
}

fn h_route_table(_call: &ApiCall) -> Result<Value, InvokeError> {
    let rows: Vec<Value> = all_apis()
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "domain": s.domain,
                "tier": s.tier.code(),
                "flags": s.flags.iter().collect::<Vec<&String>>(),
            })
        })
        .collect();
    Ok(json!({ "count": rows.len(), "apis": rows }))
}

fn h_route_resolve(call: &ApiCall) -> Result<Value, InvokeError> {
    let id = call.param_str("api").ok_or(InvokeError::BadParams)?;
    describe(id).map(|d| json!({ "entry": d })).ok_or(InvokeError::InvalidTarget)
}

fn h_tier_query(call: &ApiCall) -> Result<Value, InvokeError> {
    let id = call.param_str("api").ok_or(InvokeError::BadParams)?;
    let s = spec(id).ok_or(InvokeError::InvalidTarget)?;
    Ok(json!({ "api": id, "tier": s.tier.code(), "needs_confirmation": s.needs_confirmation() }))
}

fn h_outer_query(call: &ApiCall) -> Result<Value, InvokeError> {
    let id = call.param_str("api").ok_or(InvokeError::BadParams)?;
    let s = spec(id).ok_or(InvokeError::InvalidTarget)?;
    Ok(json!({
        "api": id,
        "reachable": s.tier == ApiTier::Outer && !s.has("owner"),
        "tier": s.tier.code(),
    }))
}

fn h_cli_commands(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({ "commands": CLI_COMMANDS, "count": CLI_COMMANDS.len() }))
}

fn h_model_slots(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({ "slots": MODEL_SLOTS, "count": MODEL_SLOTS.len() }))
}

fn h_translate(call: &ApiCall) -> Result<Value, InvokeError> {
    let req = parse_translate_request(&call.params).map_err(|_| InvokeError::BadParams)?;
    Ok(pending_translate(&req))
}

fn h_rank(call: &ApiCall) -> Result<Value, InvokeError> {
    let req = parse_rank_request(&call.params).map_err(|_| InvokeError::BadParams)?;
    Ok(pending_rank(&req))
}

fn h_diag_health(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({
        "healthy": true,
        "catalog_valid": validate_apis().is_ok(),
        "docs_valid": validate_docs().is_ok(),
        "apis": count(),
    }))
}

fn h_settings_validate(call: &ApiCall) -> Result<Value, InvokeError> {
    let valid = call.params.is_object();
    if !valid {
        return Err(InvokeError::BadParams);
    }
    Ok(json!({ "valid": true, "keys": call.params.as_object().map(|m| m.len()).unwrap_or(0) }))
}

fn h_path_validate(call: &ApiCall) -> Result<Value, InvokeError> {
    let path = call.param_str("path").ok_or(InvokeError::BadParams)?;
    let valid = !path.is_empty() && !path.contains("..") && !path.contains('\0');
    Ok(json!({ "path": path, "valid": valid }))
}

fn h_popup_state(_call: &ApiCall) -> Result<Value, InvokeError> {
    Ok(json!({ "open": 0, "missing_close_paths": [] }))
}

/// Validate a raw params payload before it reaches any handler.
pub fn params_within_budget(params: &Value) -> bool {
    payload_size(params) <= MAX_PARAMS_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::api_catalog::all_apis;

    fn call(api: &str, params: Value) -> ApiCall {
        ApiCall {
            api: api.to_string(),
            actor: "owner".to_string(),
            target: "target".to_string(),
            transport: "in_process".to_string(),
            params,
        }
    }

    #[test]
    fn builtin_registry_only_registers_catalogue_ids() {
        let mut r = HandlerRegistry::new();
        assert!(!r.register("not.in.catalog", h_boot_state));
        assert!(r.register("launcher.boot.read_state", h_boot_state));
        assert!(r.contains("launcher.boot.read_state"));
        assert_eq!(r.len(), 1);
        let ids = r.ids();
        assert_eq!(ids, vec!["launcher.boot.read_state"]);
    }

    #[test]
    fn builtin_registry_covers_expected_handlers() {
        let r = HandlerRegistry::builtin();
        assert!(r.len() >= BUILTIN_MIN, "len={}", r.len());
        for id in ["launcher.boot.health_probe", "route.table.read", "model.translate.invoke",
                   "cli.command.list", "security.policy.read"] {
            assert!(r.contains(id), "missing handler {}", id);
        }
        for id in r.ids() {
            assert!(spec(id).is_some(), "handler outside catalogue: {}", id);
        }
    }

    #[test]
    fn dispatch_reports_ok_bad_params_and_not_implemented() {
        let r = HandlerRegistry::builtin();
        let ok = r.dispatch(&call("launcher.boot.read_build_info", json!({})));
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["code"], "ok");
        assert_eq!(ok["result"]["api_version"], API_DOC_VERSION);

        let bad = r.dispatch(&call("launcher.boot.select_mode", json!({ "mode": "warp" })));
        assert_eq!(bad["ok"], false);
        assert_eq!(bad["code"], "bad_params");

        let missing = r.dispatch(&call("instance.list", json!({})));
        assert_eq!(missing["ok"], false);
        assert_eq!(missing["code"], "not_implemented");
        assert!(missing["result"].is_null());
    }

    #[test]
    fn route_handlers_read_the_catalogue() {
        let r = HandlerRegistry::builtin();
        let table = r.dispatch(&call("route.table.read", json!({})));
        assert_eq!(table["ok"], true);
        assert_eq!(table["result"]["count"].as_u64(), Some(count() as u64));
        let tier = r.dispatch(&call("route.tier.query", json!({ "api": "route.table.read" })));
        assert_eq!(tier["result"]["tier"], "inner");
        let outer = r.dispatch(&call("route.outer.query", json!({ "api": "route.table.read" })));
        assert_eq!(outer["result"]["reachable"], false);
        let resolved = r.dispatch(&call("route.table.resolve", json!({ "api": "download.progress.read" })));
        assert_eq!(resolved["result"]["entry"]["domain"], "download");
    }

    #[test]
    fn model_handlers_use_the_documented_contracts() {
        let r = HandlerRegistry::builtin();
        let t = r.dispatch(&call("model.translate.invoke",
            json!({ "text": ["hello"], "target_locale": "zh-CN" })));
        assert_eq!(t["ok"], true);
        assert_eq!(t["result"]["translations"][0]["text"], Value::Null);
        let bad_t = r.dispatch(&call("model.translate.invoke", json!({ "target_locale": "zh-CN" })));
        assert_eq!(bad_t["code"], "bad_params");
        let rank = r.dispatch(&call("model.rank.invoke",
            json!({ "query": "q", "documents": [{ "id": "a", "score": 1 }, { "id": "b", "score": 9 }] })));
        assert_eq!(rank["ok"], true);
        assert_eq!(rank["result"]["results"][0]["id"], "b");
    }

    #[test]
    fn validation_and_path_handlers_reject_bad_input() {
        let r = HandlerRegistry::builtin();
        let v = r.dispatch(&call("settings.validate", json!({ "theme": "dark" })));
        assert_eq!(v["result"]["valid"], true);
        assert_eq!(r.dispatch(&call("settings.validate", json!("nope")))["code"], "bad_params");
        let p = r.dispatch(&call("storage.path.validate", json!({ "path": "../etc" })));
        assert_eq!(p["result"]["valid"], false);
        let good = r.dispatch(&call("storage.path.validate", json!({ "path": "saves/world" })));
        assert_eq!(good["result"]["valid"], true);
    }

    #[test]
    fn params_budget_is_bounded() {
        assert!(params_within_budget(&json!({ "a": 1 })));
        let big = json!({ "blob": "x".repeat(MAX_PARAMS_BYTES + 8) });
        assert!(!params_within_budget(&big));
    }

    #[test]
    fn every_catalogue_api_is_documented_or_known() {
        let docs = crate::plugins::api_docs::all_docs();
        assert_eq!(docs.len(), all_apis().len());
        assert_eq!(validate_docs(), Ok(()));
    }
}
