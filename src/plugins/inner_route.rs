//! 105: secure runtime state machine.
//!
//! Pure in-memory decision layer. It never reads a token file, never opens a
//! socket, never spawns a process and never persists a secret. Credentials are
//! reachable only through an abstract in-process operation whose result is a
//! code, and every attempt writes a code-only audit line that certified inner
//! plugins (or the owner) can watch.
use crate::plugins::api_catalog::{
    all_apis, count, domains, spec, summary, validate_apis, ActorTier,
    RouteDecision, Transport, CATALOG_DOMAIN_COUNT, MIN_API_COUNT,
};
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct SecureRuntime {
    certified: BTreeSet<String>,
    confirm_all: bool,
    confirmed_ops: BTreeSet<String>,
    deleted: BTreeSet<String>,
    watchers: BTreeSet<String>,
    audit: Vec<String>,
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
        self.confirmed_ops.insert(format!("{}|{}", api, identity_hash(target).0));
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
    use crate::plugins::api_catalog::ApiTier;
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
        assert_eq!(st["catalog"]["domains"].as_u64(), Some(28));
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
        assert_eq!(m.len(), 28);
        assert!(m.values().all(|n| *n >= 8));
        assert!(m.values().sum::<usize>() >= 200);
        assert!(spec("plugin.list").is_some());
        assert!(spec("download.progress.read").is_some());
        assert!(spec("model.translate.invoke").is_some());
        assert_eq!(ApiTier::parse("core"), Some(ApiTier::Core));
    }
}
