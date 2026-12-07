//! 102: host capability bridge.
//!
//! Plugins call the launcher's already-vendored third-party libraries through
//! the unified API collection. They cannot register `host.*` ids themselves;
//! the host installs these handlers once and grants them per plugin.
use crate::core::envelope::derive_id;
use crate::plugins::api_registry::{ApiFn, ApiRegistry, CallResult, HOST_PROVIDER, RegisterResult};
use crate::plugins::identity::identity_hash;
use crate::plugins::util::{CLI_SENDER, HOST_SENDER};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HOST_PREFIX: &str = "host.";
pub const HOST_VERSION: &str = "1.0.0";
pub const WILDCARD_GRANT: &str = "host.*";

pub const HOST_APIS: &[(&str, &str)] = &[
    ("host.uuid.v5", "uuid"),
    ("host.semver.matches", "semver"),
    ("host.json.canonical", "serde_json"),
    ("host.hash.identity", "ed25519-compact+hex"),
    ("host.time.unix", "std"),
];

pub fn host_api_ids() -> Vec<&'static str> {
    HOST_APIS.iter().map(|(id, _)| *id).collect()
}

/// RFC 9562 version-5 UUID through the vendored `uuid` crate; the same
/// helper backs the launcher's own envelope request ids.
fn uuid_v5(v: &Value) -> Value {
    let name = v.get("name").and_then(Value::as_str).unwrap_or("");
    json!({ "uuid": derive_id(name), "version": "v5" })
}

fn semver_matches(v: &Value) -> Value {
    let version = v.get("version").and_then(Value::as_str).unwrap_or("");
    let requirement = v.get("req").and_then(Value::as_str).unwrap_or("");
    let parsed = match semver::Version::parse(version) {
        Ok(x) => x,
        Err(_) => return json!({ "matches": false, "error": "invalid_version" }),
    };
    let req = match semver::VersionReq::parse(requirement) {
        Ok(x) => x,
        Err(_) => return json!({ "matches": false, "error": "invalid_req" }),
    };
    json!({ "matches": req.matches(&parsed) })
}

fn json_canonical(v: &Value) -> Value {
    let s = serde_json::to_string(v).unwrap_or_else(|_| "{}".to_string());
    json!({ "canonical": s })
}

fn hash_identity(v: &Value) -> Value {
    let id = v.get("id").and_then(Value::as_str).unwrap_or("");
    json!({ "identity": identity_hash(id).0, "bytes": 32 })
}

fn time_unix(_v: &Value) -> Value {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    json!({ "unix": secs })
}

fn handler_for(id: &str) -> Option<ApiFn> {
    match id {
        "host.uuid.v5" => Some(uuid_v5),
        "host.semver.matches" => Some(semver_matches),
        "host.json.canonical" => Some(json_canonical),
        "host.hash.identity" => Some(hash_identity),
        "host.time.unix" => Some(time_unix),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct HostCall {
    pub code: String,
    pub value: Value,
    pub envelope: Option<crate::core::envelope::Envelope>,
}

#[derive(Debug, Clone, Default)]
pub struct HostBridge {
    grants: BTreeMap<String, BTreeSet<String>>,
}

impl HostBridge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Install every host capability into the shared API collection.
    pub fn install(reg: &mut ApiRegistry) -> Vec<&'static str> {
        let mut installed = Vec::new();
        for entry in HOST_APIS {
            let id = entry.0;
            if let Some(h) = handler_for(id) {
                if reg.register(id, HOST_PROVIDER, HOST_VERSION, h, &[]) == RegisterResult::Ok {
                    installed.push(id);
                }
            }
        }
        installed
    }

    pub fn grant(&mut self, plugin: &str, api: &str) -> bool {
        if !host_api_ids().contains(&api) && api != WILDCARD_GRANT {
            return false;
        }
        self.grants
            .entry(plugin.to_string())
            .or_default()
            .insert(api.to_string());
        true
    }

    pub fn revoke(&mut self, plugin: &str, api: &str) -> bool {
        self.grants.get_mut(plugin).is_some_and(|s| s.remove(api))
    }

    pub fn revoke_all(&mut self, plugin: &str) {
        self.grants.remove(plugin);
    }

    pub fn is_granted(&self, plugin: &str, api: &str) -> bool {
        if plugin == HOST_SENDER || plugin == CLI_SENDER {
            return true;
        }
        self.grants.get(plugin).is_some_and(|s| s.contains(api) || s.contains(WILDCARD_GRANT))
    }

    pub fn granted(&self, plugin: &str) -> Vec<String> {
        self.grants.get(plugin).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }

    /// Capability-gated invocation. Host and CLI bypass grants by design;
    /// every other caller needs an explicit grant.
    pub fn call(&self, reg: &ApiRegistry, plugin: &str, api: &str, payload: &Value) -> HostCall {
        if !host_api_ids().contains(&api) {
            return HostCall {
                code: "unknown_host_api".to_string(),
                value: json!({ "error": "unknown_host_api" }),
                envelope: None,
            };
        }
        if !self.is_granted(plugin, api) {
            return HostCall {
                code: "permission_denied".to_string(),
                value: json!({ "error": "permission_denied" }),
                envelope: None,
            };
        }
        let out: CallResult = reg.call(api, payload);
        HostCall {
            code: out.outcome.code().to_string(),
            value: out.value,
            envelope: Some(out.envelope),
        }
    }

    pub fn snapshot(&self) -> Value {
        json!({
            "apis": host_api_ids(),
            "grantees": self.grants.len(),
            "wildcard": WILDCARD_GRANT,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_registers_all_five_capabilities() {
        let mut reg = ApiRegistry::new();
        let installed = HostBridge::install(&mut reg);
        assert_eq!(installed.len(), 5);
        for (id, _) in HOST_APIS {
            assert!(reg.exists(id), "missing {}", id);
        }
        assert_eq!(HostBridge::install(&mut reg).len(), 0);
    }

    #[test]
    fn uuid_v5_is_deterministic_and_uses_the_launcher_helper() {
        let a = uuid_v5(&json!({"name": "alpha"}));
        let b = uuid_v5(&json!({"name": "alpha"}));
        let c = uuid_v5(&json!({"name": "beta"}));
        assert_eq!(a, b);
        assert_ne!(a["uuid"], c["uuid"]);
        assert_eq!(a["uuid"], derive_id("alpha"));
        assert_eq!(a["version"], "v5");
    }

    #[test]
    fn semver_json_hash_time_handlers() {
        assert_eq!(semver_matches(&json!({"version": "1.4.2", "req": "^1.0"}))["matches"], true);
        assert_eq!(semver_matches(&json!({"version": "2.0.0", "req": "^1.0"}))["matches"], false);
        assert_eq!(semver_matches(&json!({"version": "bad", "req": "^1"}))["error"], "invalid_version");
        assert_eq!(json_canonical(&json!({"b": 1, "a": 2}))["canonical"], "{\"a\":2,\"b\":1}");
        assert_eq!(hash_identity(&json!({"id": "alpha"}))["identity"], identity_hash("alpha").0);
        assert!(time_unix(&json!({}))["unix"].as_u64().is_some());
    }

    #[test]
    fn grants_are_required_for_plugins_but_not_for_host_or_cli() {
        let mut reg = ApiRegistry::new();
        HostBridge::install(&mut reg);
        let mut bridge = HostBridge::new();
        let denied = bridge.call(&reg, "alpha", "host.uuid.v5", &json!({"name": "x"}));
        assert_eq!(denied.code, "permission_denied");
        assert!(bridge.grant("alpha", "host.uuid.v5"));
        let ok = bridge.call(&reg, "alpha", "host.uuid.v5", &json!({"name": "x"}));
        assert_eq!(ok.code, "ok");
        assert_eq!(ok.value["uuid"], derive_id("x"));
        assert!(ok.envelope.is_some());
        assert_eq!(bridge.call(&reg, HOST_SENDER, "host.uuid.v5", &json!({})).code, "ok");
        assert_eq!(bridge.call(&reg, CLI_SENDER, "host.semver.matches", &json!({})).code, "ok");
        assert_eq!(bridge.call(&reg, "alpha", "host.time.unix", &json!({})).code, "permission_denied");
        assert!(!bridge.grant("alpha", "not.a.host.api"));
        assert_eq!(bridge.call(&reg, "alpha", "not.a.host.api", &json!({})).code, "unknown_host_api");
    }

    #[test]
    fn wildcard_and_revoke_and_snapshot() {
        let mut reg = ApiRegistry::new();
        HostBridge::install(&mut reg);
        let mut b = HostBridge::new();
        assert!(b.grant("alpha", WILDCARD_GRANT));
        assert!(b.is_granted("alpha", "host.hash.identity"));
        assert_eq!(b.granted("alpha"), vec![WILDCARD_GRANT]);
        assert!(b.revoke("alpha", WILDCARD_GRANT));
        assert!(!b.is_granted("alpha", "host.hash.identity"));
        assert_eq!(b.snapshot()["apis"].as_array().map(|v| v.len()), Some(5));
    }
}
