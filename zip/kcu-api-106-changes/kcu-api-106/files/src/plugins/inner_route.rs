//! 105: secure runtime state machine.
//!
//! Pure in-memory decision layer. It never reads a token file, never opens a
//! socket, never spawns a process and never persists a secret. Credentials are
//! reachable only through an abstract in-process operation whose result is a
//! code, and every attempt writes a code-only audit line that certified inner
//! plugins (or the owner) can watch.
use crate::plugins::api_catalog::{
    all_apis, count, domains, spec, summary, validate_apis, ActorTier, ApiTier,
    RouteDecision, Transport, CATALOG_DOMAIN_COUNT, MIN_API_COUNT,
};
use crate::core::envelope::derive_id;
use crate::plugins::api_docs::{doc_count, validate_docs, API_DOC_VERSION};
use crate::plugins::api_invoke::{params_within_budget, ApiCall, HandlerRegistry};
use crate::plugins::identity::identity_hash;
use crate::plugins::util::valid_id;
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecureActor {
    Owner,
    Plugin(String),
}

impl SecureActor {
    pub fn parse(s: &str) -> Option<SecureActor> {
        if s == "owner" {
            return Some(SecureActor::Owner);
        }
        let id = s.strip_prefix("plugin:")?;
        if !valid_id(id) {
            return None;
        }
        Some(SecureActor::Plugin(id.to_string()))
    }
    pub fn code(&self) -> String {
        match self {
            SecureActor::Owner => "owner".to_string(),
            SecureActor::Plugin(id) => format!("plugin:{}", id),
        }
    }
    pub fn id(&self) -> &str {
        match self {
            SecureActor::Owner => "owner",
            SecureActor::Plugin(id) => id.as_str(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecureError {
    BadActor,
    NotOwner,
    PluginCannotConfirm,
    UnknownTransport,
    DeniedRemoteTransport,
    AuditRestricted,
    UnknownApi,
    UnknownPending,
}

impl SecureError {
    pub fn code(&self) -> &'static str {
        match self {
            SecureError::BadActor => "bad_actor",
            SecureError::NotOwner => "not_owner",
            SecureError::PluginCannotConfirm => "plugin_cannot_confirm",
            SecureError::UnknownTransport => "unknown_transport",
            SecureError::DeniedRemoteTransport => "denied_remote_transport",
            SecureError::AuditRestricted => "audit_restricted",
            SecureError::UnknownApi => "unknown_api",
            SecureError::UnknownPending => "unknown_pending",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConfirmation {
    pub id: String,
    pub actor: String,
    pub api: String,
    pub target: String,
    pub transport: String,
    pub count: u32,
}

#[derive(Debug, Clone)]
pub struct SecureRuntime {
    certified: BTreeSet<String>,
    confirm_all: bool,
    confirmed_ops: BTreeSet<String>,
    deleted: BTreeSet<String>,
    watchers: BTreeSet<String>,
    audit: Vec<String>,
    pending: Vec<PendingConfirmation>,
    invocations: u64,
    revision: u64,
}

impl Default for SecureRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl SecureRuntime {
    pub fn new() -> Self {
        Self {
            certified: BTreeSet::new(),
            confirm_all: false,
            confirmed_ops: BTreeSet::new(),
            deleted: BTreeSet::new(),
            watchers: BTreeSet::new(),
            audit: Vec::new(),
            pending: Vec::new(),
            invocations: 0,
            revision: 0,
        }
    }

    fn log(&mut self, actor: &SecureActor, api: &str, decision: &str, target: &str, tr: Transport) {
        let opaque = identity_hash(target).0;
        self.audit.push(format!(
            "[KCU] secure actor={} api={} decision={} target={} transport={} rev={}",
            actor.code(), api, decision, opaque, tr.code(), self.revision
        ));
        if self.audit.len() > 4096 {
            self.audit.remove(0);
        }
    }

    pub fn actor_tier(&self, actor: &SecureActor) -> ActorTier {
        match actor {
            SecureActor::Owner => ActorTier::Owner,
            SecureActor::Plugin(id) => {
                if self.certified.contains(id) {
                    ActorTier::CertifiedInner
                } else {
                    ActorTier::OuterPlugin
                }
            }
        }
    }

    /// Owner-only certification. A plugin can never certify itself or another
    /// plugin; otherwise the inner layer would be self-granting.
    pub fn certify(&mut self, actor: &SecureActor, plugin: &str) -> Result<(), SecureError> {
        if !matches!(actor, SecureActor::Owner) {
            return Err(SecureError::NotOwner);
        }
        if !valid_id(plugin) {
            return Err(SecureError::BadActor);
        }
        self.certified.insert(plugin.to_string());
        self.revision += 1;
        self.log(actor, "route.plugin.certify", "certified", plugin, Transport::InProcess);
        Ok(())
    }

    pub fn revoke_cert(&mut self, actor: &SecureActor, plugin: &str) -> Result<(), SecureError> {
        if !matches!(actor, SecureActor::Owner) {
            return Err(SecureError::NotOwner);
        }
        self.certified.remove(plugin);
        self.revision += 1;
        self.log(actor, "route.plugin.revoke", "revoked", plugin, Transport::InProcess);
        Ok(())
    }

    pub fn is_certified(&self, plugin: &str) -> bool {
        self.certified.contains(plugin)
    }

    /// One-click authorization of all pending confirmations for this session.
    /// Only the user (owner) can grant it; plugins cannot self-confirm.
    pub fn approve_all(&mut self, actor: &SecureActor) -> Result<(), SecureError> {
        if !matches!(actor, SecureActor::Owner) {
            return Err(SecureError::PluginCannotConfirm);
        }
        self.confirm_all = true;
        self.pending.clear();
        self.revision += 1;
        self.log(actor, "security.confirm.approve_all", "granted", "all", Transport::InProcess);
        Ok(())
    }

    pub fn revoke_all(&mut self, actor: &SecureActor) -> Result<(), SecureError> {
        if !matches!(actor, SecureActor::Owner) {
            return Err(SecureError::PluginCannotConfirm);
        }
        self.confirm_all = false;
        self.confirmed_ops.clear();
        self.revision += 1;
        self.log(actor, "security.confirm.revoke_all", "revoked", "all", Transport::InProcess);
        Ok(())
    }

    pub fn confirm_one(&mut self, actor: &SecureActor, api: &str, target: &str) -> Result<(), SecureError> {
        if !matches!(actor, SecureActor::Owner) {
            return Err(SecureError::PluginCannotConfirm);
        }
        if spec(api).is_none() {
            return Err(SecureError::UnknownApi);
        }
        let digest = identity_hash(target).0;
        self.confirmed_ops.insert(format!("{}|{}", api, digest));
        self.pending.retain(|p| !(p.api == api && identity_hash(&p.target).0 == digest));
        self.log(actor, api, "confirmed", target, Transport::InProcess);
        Ok(())
    }

    fn confirmed(&self, api: &str, target: &str) -> bool {
        self.confirm_all || self.confirmed_ops.contains(&format!("{}|{}", api, identity_hash(target).0))
    }

    /// Single gate used by the CLI and (future) real dispatchers.
    pub fn check(
        &mut self,
        actor: &SecureActor,
        api: &str,
        target: &str,
        alias_target: Option<&str>,
        behalf_tail: Option<&str>,
        transport: Transport,
    ) -> RouteDecision {
        let Some(s) = spec(api) else {
            self.log(actor, api, "unknown_api", target, transport);
            return RouteDecision::UnknownApi;
        };
        let d = crate::plugins::api_catalog::route(
            &s,
            self.actor_tier(actor),
            self.confirmed(api, target),
            transport,
            actor.id(),
            target,
            alias_target,
            behalf_tail,
        );
        self.log(actor, api, d.code(), target, transport);
        d
    }

    /// Destructive delete demo. It only mutates an in-memory set; no real file
    /// is touched. Without user confirmation it is refused.
    pub fn delete(&mut self, actor: &SecureActor, target: &str) -> Value {
        let d = self.check(actor, "cli.command.delete", target, None, None, Transport::InProcess);
        if d.allowed() {
            self.deleted.insert(target.to_string());
        }
        json!({ "ok": d.allowed(), "code": d.code(), "deleted": self.deleted.contains(target),
                "target": target })
    }

    /// Abstract credential operation. The token bytes stay inside the host;
    /// the caller receives only a result code and an audit sequence number.
    /// Remote / external-tool / subprocess / URL transports are refused.
    pub fn credential_use(
        &mut self,
        actor: &SecureActor,
        scope: &str,
        operation: &str,
        transport: Transport,
    ) -> Result<Value, SecureError> {
        if !transport.local_only() {
            self.log(actor, "auth.use_credential", "denied_remote_transport", scope, transport);
            return Err(SecureError::DeniedRemoteTransport);
        }
        if !valid_id(scope) || !valid_id(operation) {
            return Err(SecureError::BadActor);
        }
        let d = self.check(actor, "auth.use_credential", scope, None, None, transport);
        let seq = self.audit.len();
        Ok(json!({
            "ok": d.allowed(),
            "code": d.code(),
            "scope": scope,
            "operation": operation,
            "result": "performed",
            "token": Value::Null,
            "transport": transport.code(),
            "audit_seq": seq,
            "rule": "credential_never_leaves_host_and_is_never_logged",
        }))
    }

    pub fn watch(&mut self, actor: &SecureActor) -> Result<usize, SecureError> {
        if self.actor_tier(actor) == ActorTier::OuterPlugin {
            return Err(SecureError::AuditRestricted);
        }
        self.watchers.insert(actor.code());
        Ok(self.audit.len())
    }

    /// Full audit view is restricted to the owner and certified inner plugins.
    /// Outer plugins only get counts, never other actors' lines.
    pub fn audit_view(&self, actor: &SecureActor) -> Result<&[String], SecureError> {
        if self.actor_tier(actor) == ActorTier::OuterPlugin {
            return Err(SecureError::AuditRestricted);
        }
        Ok(&self.audit)
    }

    pub fn pending_confirmations(&self) -> &[PendingConfirmation] {
        &self.pending
    }

    /// Pending confirmations waiting for the owner. Owner and certified inner
    /// plugins see full rows; outer plugins only see opaque target digests.
    pub fn pending_list(&self, actor: &SecureActor) -> Value {
        let full_view = matches!(actor, SecureActor::Owner)
            || self.actor_tier(actor) == ActorTier::CertifiedInner;
        let rows: Vec<Value> = self
            .pending
            .iter()
            .map(|p| {
                if full_view {
                    json!({
                        "id": p.id, "actor": p.actor, "api": p.api,
                        "target": p.target, "transport": p.transport, "count": p.count,
                    })
                } else {
                    json!({
                        "id": p.id, "api": p.api, "target": identity_hash(&p.target).0,
                        "transport": p.transport, "count": p.count,
                    })
                }
            })
            .collect();
        json!({
            "ok": true, "code": "ok", "count": rows.len(),
            "pending": rows, "full_view": full_view,
        })
    }

    fn enqueue_pending(
        &mut self,
        actor: &SecureActor,
        api: &str,
        target: &str,
        transport: Transport,
    ) -> String {
        let id = derive_id(&format!("kcu/pending/{}/{}/{}", actor.code(), api, target));
        if let Some(p) = self.pending.iter_mut().find(|p| p.id == id) {
            p.count = p.count.saturating_add(1);
        } else {
            self.pending.push(PendingConfirmation {
                id: id.clone(),
                actor: actor.code(),
                api: api.to_string(),
                target: target.to_string(),
                transport: transport.code().to_string(),
                count: 1,
            });
        }
        self.revision += 1;
        id
    }

    /// Approve one pending confirmation by its id. Owner only.
    pub fn approve_pending(
        &mut self,
        actor: &SecureActor,
        pending_id: &str,
    ) -> Result<Value, SecureError> {
        if !matches!(actor, SecureActor::Owner) {
            return Err(SecureError::PluginCannotConfirm);
        }
        let Some(pos) = self.pending.iter().position(|p| p.id == pending_id) else {
            return Err(SecureError::UnknownPending);
        };
        let p = self.pending.remove(pos);
        self.confirmed_ops
            .insert(format!("{}|{}", p.api, identity_hash(&p.target).0));
        self.revision += 1;
        self.log(actor, &p.api, "confirmed_pending", &p.target, Transport::InProcess);
        Ok(json!({
            "ok": true, "code": "confirmed", "pending_id": pending_id,
            "api": p.api, "target": p.target,
        }))
    }

    /// Unified API invocation: gate, pending queue, abstract core call,
    /// stateful control or handler dispatch. Never performs IO.
    pub fn invoke(
        &mut self,
        actor: &SecureActor,
        api: &str,
        target: &str,
        params: &Value,
        transport: Transport,
    ) -> Value {
        let registry = HandlerRegistry::builtin();
        self.invoke_with(&registry, actor, api, target, params, transport)
    }

    pub fn invoke_with(
        &mut self,
        registry: &HandlerRegistry,
        actor: &SecureActor,
        api: &str,
        target: &str,
        params: &Value,
        transport: Transport,
    ) -> Value {
        self.invocations += 1;
        let request_id = derive_id(&format!(
            "kcu/api/{}/{}/{}/{}",
            actor.code(), api, target, self.invocations
        ));
        let Some(s) = spec(api) else {
            self.log(actor, api, "unknown_api", target, transport);
            return json!({
                "ok": false, "allowed": false, "code": "unknown_api",
                "decision": "unknown_api", "api": api, "tier": "unknown",
                "request_id": request_id, "audit_seq": self.audit.len(),
                "result": Value::Null,
            });
        };
        if !params_within_budget(params) {
            self.log(actor, api, "bad_params", target, transport);
            return json!({
                "ok": false, "allowed": false, "code": "bad_params",
                "decision": "allowed", "api": api, "tier": s.tier.code(),
                "request_id": request_id, "audit_seq": self.audit.len(),
                "result": Value::Null,
            });
        }
        let control = matches!(
            api,
            "security.confirm.one" | "security.confirm.approve_all" | "security.confirm.revoke_all"
        );
        let decision = if control {
            let d = crate::plugins::api_catalog::route(
                &s, self.actor_tier(actor), true, transport, actor.id(), target, None, None,
            );
            self.log(actor, api, d.code(), target, transport);
            d
        } else {
            self.check(actor, api, target, None, None, transport)
        };
        if decision == RouteDecision::NeedsConfirmation {
            let pending_id = self.enqueue_pending(actor, api, target, transport);
            return json!({
                "ok": false, "allowed": false, "code": "needs_confirmation",
                "decision": decision.code(), "api": api, "tier": s.tier.code(),
                "request_id": request_id, "audit_seq": self.audit.len(),
                "pending_id": pending_id,
                "result": { "owner_confirmation_required": true },
            });
        }
        if !decision.allowed() {
            return json!({
                "ok": false, "allowed": false, "code": decision.code(),
                "decision": decision.code(), "api": api, "tier": s.tier.code(),
                "request_id": request_id, "audit_seq": self.audit.len(),
                "result": Value::Null,
            });
        }
        let (ok, code, result) =
            self.run_allowed(registry, actor, api, target, params, transport);
        self.log(actor, api, &format!("done:{}", code), target, transport);
        json!({
            "ok": ok, "allowed": true, "code": code, "decision": decision.code(),
            "api": api, "tier": s.tier.code(), "request_id": request_id,
            "audit_seq": self.audit.len(), "result": result,
        })
    }

    fn run_allowed(
        &mut self,
        registry: &HandlerRegistry,
        actor: &SecureActor,
        api: &str,
        target: &str,
        params: &Value,
        transport: Transport,
    ) -> (bool, String, Value) {
        let s = match spec(api) {
            Some(s) => s,
            None => return (false, "unknown_api".to_string(), Value::Null),
        };
        if s.tier == ApiTier::Core {
            let scope = params.get("scope").and_then(Value::as_str).unwrap_or("default");
            let op = params.get("operation").and_then(Value::as_str).unwrap_or("invoke");
            if !valid_id(scope) || !valid_id(op) {
                return (false, "bad_params".to_string(), Value::Null);
            }
            return (
                true,
                "ok".to_string(),
                json!({
                    "performed": true, "scope": scope, "operation": op,
                    "token": Value::Null, "transport": transport.code(),
                    "rule": "credential_never_leaves_host_and_is_never_logged",
                }),
            );
        }
        match api {
            "security.confirm.pending" => {
                let v = self.pending_list(actor);
                (true, "ok".to_string(), v)
            }
            "security.confirm.one" => {
                let conf_api = params.get("api").and_then(Value::as_str).unwrap_or("");
                let conf_target = params.get("target").and_then(Value::as_str).unwrap_or(target);
                match self.confirm_one(actor, conf_api, conf_target) {
                    Ok(()) => (true, "ok".to_string(), json!({ "confirmed": true, "api": conf_api })),
                    Err(e) => (false, e.code().to_string(), Value::Null),
                }
            }
            "security.confirm.approve_all" => match self.approve_all(actor) {
                Ok(()) => (
                    true,
                    "ok".to_string(),
                    json!({ "granted": true, "scope": "all_confirmations" }),
                ),
                Err(e) => (false, e.code().to_string(), Value::Null),
            },
            "security.confirm.revoke_all" => match self.revoke_all(actor) {
                Ok(()) => (true, "ok".to_string(), json!({ "revoked": true })),
                Err(e) => (false, e.code().to_string(), Value::Null),
            },
            "route.plugin.certify" => {
                let plugin = params.get("plugin").and_then(Value::as_str).unwrap_or(target);
                match self.certify(actor, plugin) {
                    Ok(()) => (true, "ok".to_string(), json!({ "certified": plugin })),
                    Err(e) => (false, e.code().to_string(), Value::Null),
                }
            }
            "route.plugin.revoke" => {
                let plugin = params.get("plugin").and_then(Value::as_str).unwrap_or(target);
                match self.revoke_cert(actor, plugin) {
                    Ok(()) => (true, "ok".to_string(), json!({ "revoked": plugin })),
                    Err(e) => (false, e.code().to_string(), Value::Null),
                }
            }
            "route.plugin.list_certified" => (
                true,
                "ok".to_string(),
                json!({ "certified": self.certified.iter().collect::<Vec<&String>>() }),
            ),
            "cli.command.delete" => {
                self.deleted.insert(target.to_string());
                (true, "ok".to_string(), json!({ "deleted": true, "target": target }))
            }
            _ => {
                let call = ApiCall {
                    api: api.to_string(),
                    actor: actor.code(),
                    target: target.to_string(),
                    transport: transport.code().to_string(),
                    params: params.clone(),
                };
                let out = registry.dispatch(&call);
                let ok = out.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let code = out
                    .get("code")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                let result = out.get("result").cloned().unwrap_or(Value::Null);
                (ok, code, result)
            }
        }
    }

    pub fn audit_summary(&self) -> Value {
        json!({ "lines": self.audit.len(), "watchers": self.watchers.len(),
                "secret_fields": [] })
    }

    pub fn status(&self) -> Value {
        json!({
            "catalog": {
                "apis": count(),
                "min_required": MIN_API_COUNT,
                "domains": domains().len(),
                "min_domains": CATALOG_DOMAIN_COUNT,
                "valid": validate_apis() == Ok(()),
            },
            "tiers": ["outer", "inner", "core"],
            "certified_plugins": self.certified.iter().collect::<Vec<&String>>(),
            "confirm_all": self.confirm_all,
            "confirmed_ops": self.confirmed_ops.len(),
            "deleted_demo": self.deleted.len(),
            "watchers": self.watchers.len(),
            "audit_lines": self.audit.len(),
            "pending_confirmations": self.pending.len(),
            "invocations": self.invocations,
            "api_doc_version": API_DOC_VERSION,
            "docs": doc_count(),
            "docs_valid": validate_docs() == Ok(()),
            "implemented_apis": HandlerRegistry::builtin().len(),
            "revision": self.revision,
            "policy": concat!(
                "delete_needs_user_confirm;self_management_denied;",
                "core_protected_abstract_local_only;inner_requires_owner_certification"
            ),
        })
    }

    pub fn contract_snapshot() -> Value {
        json!({
            "apis": count(),
            "domains": domains(),
            "summary": summary(),
            "decisions": ["allowed", "needs_confirmation", "denied_uncertified",
                          "denied_owner_only", "denied_self_management",
                          "denied_core_protected_direct_read",
                          "denied_remote_transport", "denied_deny_all", "unknown_api"],
            "transports_local_only": ["in_process", "own_local_broker"],
            "transports_denied": ["remote", "external_tool", "subprocess", "url"],
            "core_rules": ["no_direct_token_read", "abstract_call_only",
                           "local_machine_only", "no_external_tool", "audit_visible"],
            "confirm_rules": ["destructive_requires_confirm", "owner_can_approve_all",
                              "plugin_cannot_confirm", "revoke_all_supported"],
            "self_rules": ["plugin_cannot_manage_itself", "alias_and_delegate_tail_checked"],
            "inner_rules": ["owner_certifies_plugin", "default_all_outer",
                            "uncertified_cannot_read_inner"],
            "api_doc_version": API_DOC_VERSION,
            "docs": doc_count(),
            "docs_valid": validate_docs() == Ok(()),
            "implemented_apis": HandlerRegistry::builtin().ids(),
            "response_fields": crate::plugins::api_invoke::RESPONSE_FIELDS,
            "invoke_codes": ["ok", "not_implemented", "bad_params", "invalid_target",
                             "out_of_range", "unavailable"],
            "catalog": all_apis().iter().map(|s| json!({
                "id": s.id, "domain": s.domain, "tier": s.tier.code(),
                "flags": s.flags.iter().collect::<Vec<&String>>(),
            })).collect::<Vec<Value>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn owner() -> SecureActor { SecureActor::Owner }
    fn p(id: &str) -> SecureActor { SecureActor::Plugin(id.to_string()) }

    #[test]
    fn actor_parsing_rejects_bad_ids_and_accepts_owner() {
        assert_eq!(SecureActor::parse("owner"), Some(owner()));
        assert_eq!(SecureActor::parse("plugin:p1"), Some(p("p1")));
        assert_eq!(SecureActor::parse("p1"), None);
        assert_eq!(SecureActor::parse("plugin:BAD ID"), None);
        assert_eq!(owner().id(), "owner");
    }

    #[test]
    fn default_state_is_fail_closed_and_catalog_is_valid() {
        let s = SecureRuntime::new();
        assert_eq!(validate_apis(), Ok(()));
        assert!(count() >= 200);
        assert!(!s.is_certified("p1"));
        assert!(!s.status()["confirm_all"].as_bool().unwrap_or(true));
        assert_eq!(s.status()["catalog"]["valid"].as_bool(), Some(true));
        assert_eq!(s.actor_tier(&p("p1")), ActorTier::OuterPlugin);
    }

    #[test]
    fn owner_certifies_plugin_and_inner_route_opens() {
        let mut s = SecureRuntime::new();
        assert_eq!(s.certify(&p("p1"), "p2"), Err(SecureError::NotOwner));
        assert_eq!(s.actor_tier(&p("p1")), ActorTier::OuterPlugin);
        assert_eq!(
            s.check(&p("p1"), "route.table.read", "route", None, None, Transport::InProcess),
            RouteDecision::DeniedUncertified
        );
        s.certify(&owner(), "p1").unwrap();
        assert_eq!(s.actor_tier(&p("p1")), ActorTier::CertifiedInner);
        assert_eq!(
            s.check(&p("p1"), "route.table.read", "route", None, None, Transport::InProcess),
            RouteDecision::Allowed
        );
        assert_eq!(
            s.check(&p("p2"), "route.table.read", "route", None, None, Transport::InProcess),
            RouteDecision::DeniedUncertified
        );
        s.revoke_cert(&owner(), "p1").unwrap();
        assert_eq!(s.actor_tier(&p("p1")), ActorTier::OuterPlugin);
    }

    #[test]
    fn delete_needs_confirmation_and_approve_all_unlocks_every_delete() {
        let mut s = SecureRuntime::new();
        let d = s.delete(&owner(), "cli.cmd.old");
        assert_eq!(d["code"], "needs_confirmation");
        assert_eq!(d["deleted"], false);
        assert_eq!(s.confirm_one(&p("p1"), "cli.command.delete", "cli.cmd.old"),
                   Err(SecureError::PluginCannotConfirm));
        assert_eq!(s.approve_all(&p("p1")), Err(SecureError::PluginCannotConfirm));
        s.confirm_one(&owner(), "cli.command.delete", "cli.cmd.old").unwrap();
        assert_eq!(s.delete(&owner(), "cli.cmd.old")["deleted"], true);
        assert_eq!(s.delete(&owner(), "cli.cmd.other")["code"], "needs_confirmation");
        s.approve_all(&owner()).unwrap();
        assert_eq!(s.delete(&owner(), "cli.cmd.other")["deleted"], true);
        assert_eq!(s.delete(&owner(), "cli.cmd.third")["deleted"], true);
        assert_eq!(s.delete(&p("p9"), "cli.cmd.fourth")["deleted"], true);
        s.revoke_all(&owner()).unwrap();
        assert_eq!(s.delete(&owner(), "cli.cmd.fifth")["code"], "needs_confirmation");
    }

    #[test]
    fn plugin_cannot_manage_itself_via_alias_or_delegate() {
        let mut s = SecureRuntime::new();
        s.approve_all(&owner()).unwrap();
        assert_eq!(
            s.check(&p("p1"), "plugin.unload", "p1", None, None, Transport::InProcess),
            RouteDecision::DeniedSelfManagement
        );
        assert_eq!(
            s.check(&p("p1"), "plugin.unload", "p2", Some("p1"), None, Transport::InProcess),
            RouteDecision::DeniedSelfManagement
        );
        assert_eq!(
            s.check(&p("p1"), "plugin.unload", "p2", None, Some("p1"), Transport::InProcess),
            RouteDecision::DeniedSelfManagement
        );
        assert_eq!(
            s.check(&p("p1"), "plugin.unload", "p2", None, None, Transport::InProcess),
            RouteDecision::Allowed
        );
        assert_eq!(
            s.check(&owner(), "plugin.self.manage", "p1", None, None, Transport::InProcess),
            RouteDecision::DeniedDenyAll
        );
    }

    #[test]
    fn token_file_direct_read_is_denied_for_every_actor() {
        let mut s = SecureRuntime::new();
        s.approve_all(&owner()).unwrap();
        s.certify(&owner(), "p1").unwrap();
        for a in [owner(), p("p1"), p("p2")] {
            assert_eq!(
                s.check(&a, "auth.read_token_file", "cred", None, None, Transport::InProcess),
                RouteDecision::DeniedCoreProtectedDirectRead
            );
        }
        assert_eq!(
            s.check(&owner(), "storage.protected.read", "f", None, None, Transport::InProcess),
            RouteDecision::DeniedCoreProtectedDirectRead
        );
    }

    #[test]
    fn credential_use_is_abstract_local_and_returns_no_token() {
        let mut s = SecureRuntime::new();
        let v = s.credential_use(&p("p1"), "curseforge", "sign_request", Transport::InProcess).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["result"], "performed");
        assert!(v["token"].is_null());
        assert_eq!(v["transport"], "in_process");
        assert!(v["audit_seq"].as_u64().unwrap_or(0) > 0);
        let v2 = s.credential_use(&owner(), "curseforge", "sign_request", Transport::OwnLocalBroker).unwrap();
        assert_eq!(v2["transport"], "own_local_broker");
        for t in [Transport::Remote, Transport::ExternalTool, Transport::Subprocess, Transport::Url] {
            assert_eq!(s.credential_use(&p("p1"), "curseforge", "sign_request", t),
                       Err(SecureError::DeniedRemoteTransport));
        }
    }

    #[test]
    fn remote_transport_is_refused_at_the_gate_too() {
        let mut s = SecureRuntime::new();
        s.approve_all(&owner()).unwrap();
        assert_eq!(
            s.check(&owner(), "auth.use_credential", "cred", None, None, Transport::Remote),
            RouteDecision::DeniedRemoteTransport
        );
        assert_eq!(
            s.check(&owner(), "security.credential.sign", "cred", None, None, Transport::ExternalTool),
            RouteDecision::DeniedRemoteTransport
        );
    }

    #[test]
    fn audit_is_watchable_by_owner_and_certified_only_and_never_carries_secrets() {
        let mut s = SecureRuntime::new();
        let _ = s.delete(&owner(), "cli.cmd.secret_value_abc");
        assert_eq!(s.audit_view(&p("outer")), Err(SecureError::AuditRestricted));
        assert_eq!(s.watch(&p("outer")), Err(SecureError::AuditRestricted));
        assert!(s.audit_view(&owner()).unwrap().len() >= 1);
        s.certify(&owner(), "p1").unwrap();
        assert_eq!(s.watch(&p("p1")).unwrap_or(0) >= 1, true);
        for line in s.audit_view(&owner()).unwrap() {
            assert!(line.starts_with("[KCU] secure "));
            assert!(!line.contains('\n'));
            assert!(!line.contains("secret_value_abc"));
            assert!(!line.contains("token="));
        }
        assert_eq!(s.audit_summary()["secret_fields"].as_array().map(|v| v.len()), Some(0usize));
    }

    #[test]
    fn owner_only_and_unknown_api_paths() {
        let mut s = SecureRuntime::new();
        assert_eq!(
            s.check(&p("p1"), "route.plugin.certify", "p2", None, None, Transport::InProcess),
            RouteDecision::DeniedOwnerOnly
        );
        assert_eq!(
            s.check(&owner(), "route.plugin.certify", "p2", None, None, Transport::InProcess),
            RouteDecision::Allowed
        );
        assert_eq!(
            s.check(&owner(), "not.an.api", "x", None, None, Transport::InProcess),
            RouteDecision::UnknownApi
        );
    }

    #[test]
    fn status_and_contract_snapshot_expose_the_full_all_apis() {
        let s = SecureRuntime::new();
        let st = s.status();
        assert!(st["catalog"]["apis"].as_u64().unwrap_or(0) >= 200);
        assert_eq!(st["catalog"]["domains"].as_u64(), Some(40));
        let c = SecureRuntime::contract_snapshot();
        assert_eq!(c["catalog"].as_array().map(|v| v.len()), Some(count()));
        assert_eq!(c["core_rules"].as_array().map(|v| v.len()), Some(5usize));
        assert_eq!(c["transports_denied"].as_array().map(|v| v.len()), Some(4usize));
        assert_eq!(c["inner_rules"].as_array().map(|v| v.len()), Some(3usize));
    }

    #[test]
    fn catalog_covers_every_launcher_domain_with_at_least_eight_apis() {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for e in all_apis() {
            *m.entry(e.domain).or_insert(0) += 1;
        }
        assert_eq!(m.len(), 40);
        assert!(m.values().all(|n| *n >= 8));
        assert!(m.values().sum::<usize>() >= 200);
        assert!(spec("plugin.list").is_some());
        assert!(spec("download.progress.read").is_some());
        assert!(spec("model.translate.invoke").is_some());
        assert_eq!(ApiTier::parse("core"), Some(ApiTier::Core));
    }

    #[test]
    fn invoke_runs_handlers_and_reports_not_implemented_honestly() {
        let mut s = SecureRuntime::new();
        let ok = s.invoke(&owner(), "launcher.boot.health_probe", "launcher", &json!({}), Transport::InProcess);
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["allowed"], true);
        assert_eq!(ok["code"], "ok");
        assert_eq!(ok["decision"], "allowed");
        assert_eq!(ok["tier"], "outer");
        assert!(ok["request_id"].as_str().map(|v| v.len()).unwrap_or(0) > 8);
        assert_eq!(ok["result"]["healthy"], true);
        let miss = s.invoke(&owner(), "instance.list", "instances", &json!({}), Transport::InProcess);
        assert_eq!(miss["allowed"], true);
        assert_eq!(miss["ok"], false);
        assert_eq!(miss["code"], "not_implemented");
        let unknown = s.invoke(&owner(), "not.an.api", "x", &json!({}), Transport::InProcess);
        assert_eq!(unknown["code"], "unknown_api");
    }

    #[test]
    fn invoke_gate_denies_before_handlers() {
        let mut s = SecureRuntime::new();
        let inner = s.invoke(&p("p1"), "route.table.read", "route", &json!({}), Transport::InProcess);
        assert_eq!(inner["allowed"], false);
        assert_eq!(inner["code"], "denied_uncertified");
        let token = s.invoke(&owner(), "auth.read_token_file", "cred", &json!({}), Transport::InProcess);
        assert_eq!(token["code"], "denied_core_protected_direct_read");
        let self_manage = s.invoke(&p("p1"), "plugin.unload", "p1", &json!({}), Transport::InProcess);
        assert_eq!(self_manage["code"], "denied_self_management");
        let remote = s.invoke(
            &owner(),
            "auth.use_credential",
            "cred",
            &json!({ "scope": "cf", "operation": "sign" }),
            Transport::Remote,
        );
        assert_eq!(remote["code"], "denied_remote_transport");
    }

    #[test]
    fn invoke_pending_confirmation_round_trip() {
        let mut s = SecureRuntime::new();
        let first = s.invoke(&owner(), "cli.command.delete", "cli.cmd.z", &json!({}), Transport::InProcess);
        assert_eq!(first["code"], "needs_confirmation");
        assert_eq!(first["allowed"], false);
        let pid = first["pending_id"].as_str().unwrap_or("").to_string();
        assert!(!pid.is_empty());
        let pl = s.pending_list(&owner());
        assert_eq!(pl["count"], 1);
        assert_eq!(pl["pending"][0]["target"], "cli.cmd.z");
        assert_eq!(s.pending_list(&p("p1"))["full_view"], false);
        assert_eq!(s.approve_pending(&p("p1"), &pid), Err(SecureError::PluginCannotConfirm));
        assert_eq!(s.approve_pending(&owner(), "missing"), Err(SecureError::UnknownPending));
        s.approve_pending(&owner(), &pid).unwrap();
        assert_eq!(s.pending_list(&owner())["count"], 0);
        let second = s.invoke(&owner(), "cli.command.delete", "cli.cmd.z", &json!({}), Transport::InProcess);
        assert_eq!(second["ok"], true);
        assert_eq!(second["result"]["deleted"], true);
    }

    #[test]
    fn invoke_core_abstract_returns_no_token_and_requires_local_transport() {
        let mut s = SecureRuntime::new();
        let v = s.invoke(
            &p("p1"),
            "security.credential.use",
            "cf",
            &json!({ "scope": "cf", "operation": "sign" }),
            Transport::InProcess,
        );
        assert_eq!(v["ok"], true);
        assert_eq!(v["tier"], "core");
        assert_eq!(v["result"]["performed"], true);
        assert!(v["result"]["token"].is_null());
        assert_eq!(v["result"]["transport"], "in_process");
        let bad = s.invoke(
            &p("p1"),
            "security.credential.use",
            "cf",
            &json!({ "scope": "bad scope", "operation": "sign" }),
            Transport::InProcess,
        );
        assert_eq!(bad["code"], "bad_params");
        let ext = s.invoke(
            &p("p1"),
            "security.credential.use",
            "cf",
            &json!({ "scope": "cf", "operation": "sign" }),
            Transport::ExternalTool,
        );
        assert_eq!(ext["code"], "denied_remote_transport");
    }

    #[test]
    fn invoke_stateful_control_apis_mutate_runtime() {
        let mut s = SecureRuntime::new();
        let cert = s.invoke(&p("p1"), "route.plugin.certify", "p2", &json!({}), Transport::InProcess);
        assert_eq!(cert["code"], "denied_owner_only");
        let ok = s.invoke(&owner(), "route.plugin.certify", "p2", &json!({}), Transport::InProcess);
        assert_eq!(ok["ok"], true);
        assert!(s.is_certified("p2"));
        let list = s.invoke(&p("p2"), "route.plugin.list_certified", "route", &json!({}), Transport::InProcess);
        assert_eq!(list["ok"], true);
        let denied = s.invoke(&p("p1"), "security.confirm.approve_all", "all", &json!({}), Transport::InProcess);
        assert_eq!(denied["code"], "denied_owner_only");
        let appr = s.invoke(&owner(), "security.confirm.approve_all", "all", &json!({}), Transport::InProcess);
        assert_eq!(appr["ok"], true);
        assert_eq!(s.status()["confirm_all"], true);
    }

    #[test]
    fn invoke_rejects_oversized_params_and_docs_are_valid() {
        let mut s = SecureRuntime::new();
        let big = json!({ "blob": "x".repeat(70 * 1024) });
        let out = s.invoke(&owner(), "settings.validate", "settings", &big, Transport::InProcess);
        assert_eq!(out["code"], "bad_params");
        assert_eq!(validate_docs(), Ok(()));
        assert_eq!(s.status()["docs_valid"], true);
        assert!(s.status()["implemented_apis"].as_u64().unwrap_or(0) >= 10);
    }
}
