//! 102: cross-plugin message bus.
//!
//! Directed delivery (`send`), alias routing (`resolve`), topic broadcast
//! with subscriptions, per-plugin blacklists, bounded inboxes, quotas and a
//! code-only audit trail. Payload text is never written into the audit line.
use crate::core::envelope::{Envelope, Kind};
use crate::plugins::util::{audit_line, payload_size, valid_id, MAX_PAYLOAD_BYTES};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const BUS_TARGET: &str = "plugin.bus";
pub const MAX_INBOX: usize = 64;
pub const MAX_BLACKLIST: usize = 128;
pub const MAX_ALIASES: usize = 64;
pub const MAX_SUBSCRIPTIONS: usize = 128;
pub const DEFAULT_QUOTA: u32 = 256;
pub const MAX_AUDIT: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendOutcome {
    Delivered,
    Blocked,
    QuotaExhausted,
    PayloadTooLarge,
    InvalidId,
    InboxFull,
    UnknownAlias,
    Duplicate,
}

impl SendOutcome {
    pub fn code(&self) -> &'static str {
        match self {
            SendOutcome::Delivered => "delivered",
            SendOutcome::Blocked => "blocked",
            SendOutcome::QuotaExhausted => "quota_exhausted",
            SendOutcome::PayloadTooLarge => "payload_too_large",
            SendOutcome::InvalidId => "invalid_id",
            SendOutcome::InboxFull => "inbox_full",
            SendOutcome::UnknownAlias => "unknown_alias",
            SendOutcome::Duplicate => "duplicate",
        }
    }
    pub fn delivered(&self) -> bool {
        *self == SendOutcome::Delivered
    }
}

#[derive(Debug, Clone)]
pub struct PluginMessage {
    pub from: String,
    pub to: String,
    pub topic: String,
    pub payload: Value,
    pub envelope: Envelope,
}

#[derive(Debug, Clone, Default)]
pub struct MessageBus {
    inboxes: BTreeMap<String, Vec<PluginMessage>>,
    blacklists: BTreeMap<String, BTreeSet<String>>,
    global_blocked: BTreeSet<String>,
    aliases: BTreeMap<String, BTreeMap<String, String>>,
    subscriptions: BTreeMap<String, BTreeSet<String>>,
    seen: BTreeSet<String>,
    quota: BTreeMap<String, u32>,
    used: BTreeMap<String, u32>,
    audit: Vec<Value>,
}

impl MessageBus {
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&mut self, op: &str, from: &str, to: &str, result: &str) {
        if self.audit.len() >= MAX_AUDIT {
            self.audit.remove(0);
        }
        self.audit.push(audit_line(op, from, to, result));
    }

    fn take_quota(&mut self, from: &str) -> bool {
        let limit = *self.quota.get(from).unwrap_or(&DEFAULT_QUOTA);
        let used = self.used.entry(from.to_string()).or_insert(0);
        if *used >= limit {
            return false;
        }
        *used += 1;
        true
    }

    /// Public quota tick so the runtime can charge unified API calls too.
    pub fn take(&mut self, from: &str) -> bool {
        self.take_quota(from)
    }

    pub fn set_quota(&mut self, from: &str, limit: u32) {
        self.quota.insert(from.to_string(), limit);
    }
    pub fn quota_left(&self, from: &str) -> u32 {
        let limit = *self.quota.get(from).unwrap_or(&DEFAULT_QUOTA);
        limit.saturating_sub(*self.used.get(from).unwrap_or(&0))
    }

    /// A plugin writes its own blacklist. Both directions are checked: a
    /// blocked sender cannot reach the owner, and the owner cannot send to
    /// someone it blocked. A host-level global deny applies to everyone.
    pub fn deny(&mut self, owner: &str, who: &str) -> bool {
        if !valid_id(owner) || !valid_id(who) {
            return false;
        }
        let set = self.blacklists.entry(owner.to_string()).or_default();
        if set.len() >= MAX_BLACKLIST && !set.contains(who) {
            return false;
        }
        set.insert(who.to_string());
        self.record("deny", owner, who, "ok");
        true
    }

    pub fn allow(&mut self, owner: &str, who: &str) -> bool {
        let Some(set) = self.blacklists.get_mut(owner) else {
            return false;
        };
        let ok = set.remove(who);
        self.record("allow", owner, who, if ok { "ok" } else { "absent" });
        ok
    }

    pub fn global_deny(&mut self, who: &str) -> bool {
        if !valid_id(who) {
            return false;
        }
        self.global_blocked.insert(who.to_string());
        self.record("global_deny", "host", who, "ok");
        true
    }

    pub fn global_allow(&mut self, who: &str) -> bool {
        self.global_blocked.remove(who)
    }

    pub fn is_blocked(&self, from: &str, to: &str) -> bool {
        self.global_blocked.contains(from)
            || self.global_blocked.contains(to)
            || self.blacklists.get(to).is_some_and(|s| s.contains(from))
            || self.blacklists.get(from).is_some_and(|s| s.contains(to))
    }

    pub fn blacklist_of(&self, owner: &str) -> Vec<String> {
        self.blacklists.get(owner).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }

    pub fn global_blacklist(&self) -> Vec<String> {
        self.global_blocked.iter().cloned().collect()
    }

    /// Directed routing: an alias belongs to its owner and resolves to one
    /// plugin id. A plain id resolves to itself.
    pub fn set_alias(&mut self, owner: &str, alias: &str, target: &str) -> bool {
        if !valid_id(owner) || !valid_id(alias) || !valid_id(target) {
            return false;
        }
        let map = self.aliases.entry(owner.to_string()).or_default();
        if map.len() >= MAX_ALIASES && !map.contains_key(alias) {
            return false;
        }
        map.insert(alias.to_string(), target.to_string());
        true
    }

    pub fn resolve(&self, owner: &str, to: &str) -> Option<String> {
        if !valid_id(to) {
            return None;
        }
        // `@name` is an explicit alias lookup; an unregistered alias is an
        // error. A plain name is always a regular plugin id.
        if let Some(key) = to.strip_prefix('@') {
            return self.aliases.get(owner).and_then(|m| m.get(key)).cloned();
        }
        if let Some(t) = self.aliases.get(owner).and_then(|m| m.get(to)) {
            return Some(t.clone());
        }
        Some(to.to_string())
    }

    pub fn subscribe(&mut self, plugin: &str, topic: &str) -> bool {
        if !valid_id(plugin) || !valid_id(topic) {
            return false;
        }
        let set = self.subscriptions.entry(topic.to_string()).or_default();
        if set.len() >= MAX_SUBSCRIPTIONS && !set.contains(plugin) {
            return false;
        }
        set.insert(plugin.to_string());
        true
    }

    pub fn unsubscribe(&mut self, plugin: &str, topic: &str) -> bool {
        self.subscriptions.get_mut(topic).is_some_and(|s| s.remove(plugin))
    }

    pub fn subscribers(&self, topic: &str) -> Vec<String> {
        self.subscriptions.get(topic).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }

    /// Point-to-point delivery. `to` may be an alias owned by `from`.
    pub fn send(&mut self, from: &str, to: &str, payload: &Value) -> SendOutcome {
        let outcome = self.send_inner(from, to, "", payload);
        self.record("send", from, to, outcome.code());
        outcome
    }

    fn send_inner(&mut self, from: &str, to: &str, topic: &str, payload: &Value) -> SendOutcome {
        if !valid_id(from) || !valid_id(to) {
            return SendOutcome::InvalidId;
        }
        if payload_size(payload) > MAX_PAYLOAD_BYTES {
            return SendOutcome::PayloadTooLarge;
        }
        if self.is_blocked(from, to) {
            return SendOutcome::Blocked;
        }
        let Some(resolved) = self.resolve(from, to) else {
            return SendOutcome::UnknownAlias;
        };
        if !self.take_quota(from) {
            return SendOutcome::QuotaExhausted;
        }
        let env = Envelope::new(Kind::Event, BUS_TARGET)
            .with("from", from)
            .with("to", &resolved)
            .with("topic", topic)
            .with("result", "delivered");
        if !self.seen.insert(env.request_id.clone()) {
            return SendOutcome::Duplicate;
        }
        let boxref = self.inboxes.entry(resolved.clone()).or_default();
        if boxref.len() >= MAX_INBOX {
            return SendOutcome::InboxFull;
        }
        boxref.push(PluginMessage {
            from: from.to_string(),
            to: resolved,
            topic: topic.to_string(),
            payload: payload.clone(),
            envelope: env,
        });
        SendOutcome::Delivered
    }

    /// Idempotent directed delivery: the same `(from, to, key)` is accepted
    /// once. Replays are reported as `Duplicate` instead of filling inboxes.
    pub fn send_dedup(&mut self, from: &str, to: &str, payload: &Value, key: &str) -> SendOutcome {
        if !valid_id(from) || !valid_id(to) || !valid_id(key) {
            return SendOutcome::InvalidId;
        }
        let tag = format!("{}|{}|{}", from, to, key);
        if !self.seen.insert(tag) {
            self.record("send_dedup", from, to, SendOutcome::Duplicate.code());
            return SendOutcome::Duplicate;
        }
        let outcome = self.send(from, to, payload);
        self.record("send_dedup", from, to, outcome.code());
        outcome
    }

    /// Topic broadcast. Each subscriber gets its own bounded inbox; blocked
    /// pairs are skipped, the publisher itself is not a recipient.
    pub fn broadcast(&mut self, from: &str, topic: &str, payload: &Value) -> Vec<(String, SendOutcome)> {
        let targets = self.subscribers(topic);
        let mut out = Vec::new();
        for to in targets {
            if to == from {
                continue;
            }
            let o = self.send(from, &to, payload);
            out.push((to, o));
        }
        self.record("broadcast", from, topic, "done");
        out
    }

    pub fn poll(&self, plugin: &str) -> Vec<PluginMessage> {
        self.inboxes.get(plugin).cloned().unwrap_or_default()
    }

    pub fn drain(&mut self, plugin: &str) -> Vec<PluginMessage> {
        self.inboxes.remove(plugin).unwrap_or_default()
    }

    pub fn inbox_len(&self, plugin: &str) -> usize {
        self.inboxes.get(plugin).map(|v| v.len()).unwrap_or(0)
    }

    pub fn audit(&self) -> Vec<Value> {
        self.audit.clone()
    }
    pub fn audit_len(&self) -> usize {
        self.audit.len()
    }

    /// Unload path: everything owned by one plugin disappears.
    pub fn unload(&mut self, plugin: &str) {
        self.inboxes.remove(plugin);
        self.blacklists.remove(plugin);
        self.aliases.remove(plugin);
        self.quota.remove(plugin);
        self.used.remove(plugin);
        for set in self.subscriptions.values_mut() {
            set.remove(plugin);
        }
        self.subscriptions.retain(|_, v| !v.is_empty());
        self.record("unload", "host", plugin, "ok");
    }

    pub fn snapshot(&self) -> Value {
        json!({
            "inboxes": self.inboxes.len(),
            "blacklists": self.blacklists.len(),
            "aliases": self.aliases.len(),
            "topics": self.subscriptions.len(),
            "audit": self.audit.len(),
            "global_blocked": self.global_blacklist(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directed_send_lands_in_the_right_inbox() {
        let mut b = MessageBus::new();
        assert_eq!(b.send("alpha", "beta", &json!({"n": 1})), SendOutcome::Delivered);
        assert_eq!(b.inbox_len("beta"), 1);
        assert_eq!(b.inbox_len("alpha"), 0);
        let m = &b.poll("beta")[0];
        assert_eq!(m.from, "alpha");
        assert_eq!(m.to, "beta");
        assert_eq!(m.payload, json!({"n": 1}));
        assert_eq!(m.envelope.target, BUS_TARGET);
        assert_eq!(m.envelope.payload.get("result").and_then(Value::as_str), Some("delivered"));
        assert_eq!(b.drain("beta").len(), 1);
        assert_eq!(b.inbox_len("beta"), 0);
    }

    #[test]
    fn blacklist_blocks_both_directions_and_host_global_deny() {
        let mut b = MessageBus::new();
        assert!(b.deny("beta", "alpha"));
        assert!(b.is_blocked("alpha", "beta"));
        assert!(b.is_blocked("beta", "alpha"));
        assert_eq!(b.send("alpha", "beta", &json!({})), SendOutcome::Blocked);
        assert_eq!(b.send("beta", "alpha", &json!({})), SendOutcome::Blocked);
        assert_eq!(b.blacklist_of("beta"), vec!["alpha"]);
        assert!(b.allow("beta", "alpha"));
        assert_eq!(b.send("alpha", "beta", &json!({})), SendOutcome::Delivered);
        assert!(b.global_deny("alpha"));
        assert_eq!(b.send("alpha", "gamma", &json!({})), SendOutcome::Blocked);
        assert_eq!(b.global_blacklist(), vec!["alpha"]);
        assert!(b.global_allow("alpha"));
    }

    #[test]
    fn alias_resolves_directed_target() {
        let mut b = MessageBus::new();
        assert!(b.set_alias("alpha", "ui", "plugin.ui.main"));
        assert_eq!(b.resolve("alpha", "@ui"), Some("plugin.ui.main".to_string()));
        assert_eq!(b.resolve("alpha", "plugin.ui.main"), Some("plugin.ui.main".to_string()));
        assert_eq!(b.resolve("beta", "@ui"), None);
        assert_eq!(b.send("alpha", "@ui", &json!({"go": true})), SendOutcome::Delivered);
        assert_eq!(b.inbox_len("plugin.ui.main"), 1);
        assert_eq!(b.send("alpha", "shortname", &json!({})), SendOutcome::Delivered);
        assert_eq!(b.send("beta", "@ui", &json!({})), SendOutcome::UnknownAlias);
    }

    #[test]
    fn idempotent_send_rejects_replays() {
        let mut b = MessageBus::new();
        assert_eq!(b.send_dedup("alpha", "beta", &json!({"n": 1}), "k1"), SendOutcome::Delivered);
        assert_eq!(b.send_dedup("alpha", "beta", &json!({"n": 1}), "k1"), SendOutcome::Duplicate);
        assert_eq!(b.inbox_len("beta"), 1);
        assert_eq!(b.send_dedup("alpha", "beta", &json!({"n": 2}), "k2"), SendOutcome::Delivered);
    }

    #[test]
    fn broadcast_respects_subscriptions_and_skips_publisher() {
        let mut b = MessageBus::new();
        b.subscribe("alpha", "tick");
        b.subscribe("beta", "tick");
        b.subscribe("gamma", "tick");
        let out = b.broadcast("alpha", "tick", &json!({"t": 1}));
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|(_, o)| o.delivered()));
        assert_eq!(b.inbox_len("alpha"), 0);
        assert_eq!(b.subscribers("tick"), vec!["alpha", "beta", "gamma"]);
        assert!(b.unsubscribe("beta", "tick"));
        assert_eq!(b.subscribers("tick"), vec!["alpha", "gamma"]);
    }

    #[test]
    fn quota_payload_and_inbox_are_bounded() {
        let mut b = MessageBus::new();
        b.set_quota("alpha", 2);
        assert_eq!(b.send("alpha", "beta", &json!({})), SendOutcome::Delivered);
        assert_eq!(b.send("alpha", "beta", &json!({})), SendOutcome::Delivered);
        assert_eq!(b.send("alpha", "beta", &json!({})), SendOutcome::QuotaExhausted);
        assert_eq!(b.quota_left("alpha"), 0);
        let mut c = MessageBus::new();
        let big = json!({"s": "x".repeat(MAX_PAYLOAD_BYTES + 1)});
        assert_eq!(c.send("a", "b", &big), SendOutcome::PayloadTooLarge);
        for _ in 0..MAX_INBOX {
            assert_eq!(c.send("a", "b", &json!({})), SendOutcome::Delivered);
        }
        assert_eq!(c.send("a", "b", &json!({})), SendOutcome::InboxFull);
        assert_eq!(c.send("", "b", &json!({})), SendOutcome::InvalidId);
    }

    #[test]
    fn audit_is_code_only_and_bounded() {
        let mut b = MessageBus::new();
        b.send("alpha", "beta", &json!({"secret": "do-not-log"}));
        let a = b.audit();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0]["op"], "send");
        assert!(a[0].get("secret").is_none());
        assert!(a[0].get("payload").is_none());
        for _ in 0..MAX_AUDIT + 5 {
            b.send("a", "b", &json!({}));
        }
        assert!(b.audit_len() <= MAX_AUDIT);
    }

    #[test]
    fn unload_clears_everything_owned_by_the_plugin() {
        let mut b = MessageBus::new();
        b.set_alias("alpha", "ui", "beta");
        b.deny("alpha", "gamma");
        b.subscribe("alpha", "tick");
        b.set_quota("alpha", 9);
        b.send("beta", "alpha", &json!({}));
        b.unload("alpha");
        assert_eq!(b.inbox_len("alpha"), 0);
        assert!(b.blacklist_of("alpha").is_empty());
        assert_eq!(b.subscribers("tick"), Vec::<String>::new());
        assert_eq!(b.resolve("alpha", "@ui"), None);
    }

    #[test]
    fn snapshot_has_counts_only() {
        let mut b = MessageBus::new();
        b.send("a", "b", &json!({"x": 1}));
        let s = b.snapshot();
        assert_eq!(s["inboxes"], 1);
        assert!(s.get("x").is_none());
    }
}
