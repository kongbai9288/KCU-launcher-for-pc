//! 102: each plugin owns a private registry.
//!
//! Only the owner may write its keys. A key can be published into a shared
//! read-only view so other plugins can read it without being able to modify
//! it. Unloading a plugin removes both its private and published entries.
use crate::plugins::util::{is_withheld, payload_size, valid_id, MAX_PAYLOAD_BYTES};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const MAX_KEYS_PER_PLUGIN: usize = 128;
pub const MAX_KEY_BYTES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnResult {
    Ok,
    InvalidId,
    Withheld,
    TooMany,
    PayloadTooLarge,
    NotFound,
}

impl OwnResult {
    pub fn code(&self) -> &'static str {
        match self {
            OwnResult::Ok => "ok",
            OwnResult::InvalidId => "invalid_id",
            OwnResult::Withheld => "withheld",
            OwnResult::TooMany => "too_many",
            OwnResult::PayloadTooLarge => "payload_too_large",
            OwnResult::NotFound => "not_found",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OwnRegistry {
    private: BTreeMap<String, BTreeMap<String, Value>>,
    published: BTreeMap<String, BTreeMap<String, Value>>,
}

impl OwnRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, owner: &str, key: &str, value: Value) -> OwnResult {
        if !valid_id(owner) || !valid_id(key) || key.len() > MAX_KEY_BYTES {
            return OwnResult::InvalidId;
        }
        if is_withheld(key) {
            return OwnResult::Withheld;
        }
        if payload_size(&value) > MAX_PAYLOAD_BYTES {
            return OwnResult::PayloadTooLarge;
        }
        let map = self.private.entry(owner.to_string()).or_default();
        if map.len() >= MAX_KEYS_PER_PLUGIN && !map.contains_key(key) {
            return OwnResult::TooMany;
        }
        map.insert(key.to_string(), value);
        // A published key always mirrors the latest private value.
        if let Some(pub_map) = self.published.get_mut(owner) {
            if pub_map.contains_key(key) {
                if let Some(v) = map.get(key) {
                    pub_map.insert(key.to_string(), v.clone());
                }
            }
        }
        OwnResult::Ok
    }

    pub fn get(&self, owner: &str, key: &str) -> Option<&Value> {
        self.private.get(owner).and_then(|m| m.get(key))
    }

    pub fn keys(&self, owner: &str) -> Vec<String> {
        self.private.get(owner).map(|m| m.keys().cloned().collect()).unwrap_or_default()
    }

    pub fn remove(&mut self, owner: &str, key: &str) -> OwnResult {
        let Some(map) = self.private.get_mut(owner) else {
            return OwnResult::NotFound;
        };
        if map.remove(key).is_none() {
            return OwnResult::NotFound;
        }
        if let Some(pub_map) = self.published.get_mut(owner) {
            pub_map.remove(key);
        }
        OwnResult::Ok
    }

    pub fn publish(&mut self, owner: &str, key: &str) -> OwnResult {
        let Some(v) = self.get(owner, key).cloned() else {
            return OwnResult::NotFound;
        };
        self.published
            .entry(owner.to_string())
            .or_default()
            .insert(key.to_string(), v);
        OwnResult::Ok
    }

    pub fn unpublish(&mut self, owner: &str, key: &str) -> OwnResult {
        let Some(map) = self.published.get_mut(owner) else {
            return OwnResult::NotFound;
        };
        if map.remove(key).is_none() {
            return OwnResult::NotFound;
        }
        OwnResult::Ok
    }

    /// Cross-plugin read. The caller never receives a mutable handle.
    pub fn read_shared(&self, owner: &str, key: &str) -> Option<&Value> {
        self.published.get(owner).and_then(|m| m.get(key))
    }

    pub fn published_keys(&self, owner: &str) -> Vec<String> {
        self.published.get(owner).map(|m| m.keys().cloned().collect()).unwrap_or_default()
    }

    pub fn owner_count(&self) -> usize {
        self.private.len()
    }

    pub fn unload(&mut self, owner: &str) {
        self.private.remove(owner);
        self.published.remove(owner);
    }

    pub fn snapshot(&self) -> Value {
        let owners: Vec<Value> = self
            .private
            .iter()
            .map(|(owner, map)| {
                json!({
                    "owner": owner,
                    "keys": map.len(),
                    "published": self.published_keys(owner),
                })
            })
            .collect();
        json!({ "owners": owners, "total": owners.len() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_keys_are_owner_scoped() {
        let mut r = OwnRegistry::new();
        assert_eq!(r.set("alpha", "state", json!({"n": 1})), OwnResult::Ok);
        assert_eq!(r.set("beta", "state", json!({"n": 2})), OwnResult::Ok);
        assert_eq!(r.get("alpha", "state"), Some(&json!({"n": 1})));
        assert_eq!(r.get("beta", "state"), Some(&json!({"n": 2})));
        assert_eq!(r.keys("alpha"), vec!["state"]);
        assert_eq!(r.owner_count(), 2);
    }

    #[test]
    fn shared_view_is_read_only_and_mirrors_updates() {
        let mut r = OwnRegistry::new();
        r.set("alpha", "seed", json!({"v": 7}));
        assert!(r.read_shared("alpha", "seed").is_none());
        assert_eq!(r.publish("alpha", "seed"), OwnResult::Ok);
        assert_eq!(r.read_shared("alpha", "seed"), Some(&json!({"v": 7})));
        r.set("alpha", "seed", json!({"v": 8}));
        assert_eq!(r.read_shared("alpha", "seed"), Some(&json!({"v": 8})));
        assert_eq!(r.unpublish("alpha", "seed"), OwnResult::Ok);
        assert!(r.read_shared("alpha", "seed").is_none());
        assert_eq!(r.published_keys("alpha"), Vec::<String>::new());
    }

    #[test]
    fn withheld_namespaces_cannot_be_owned() {
        let mut r = OwnRegistry::new();
        assert_eq!(r.set("alpha", "host.uuid.v5", json!({})), OwnResult::Withheld);
        assert_eq!(r.set("alpha", "core.locked.settings", json!({})), OwnResult::Withheld);
        assert_eq!(r.set("alpha", "", json!({})), OwnResult::InvalidId);
        assert_eq!(r.set("", "k", json!({})), OwnResult::InvalidId);
    }

    #[test]
    fn remove_and_bounds_and_unload() {
        let mut r = OwnRegistry::new();
        assert_eq!(r.remove("alpha", "x"), OwnResult::NotFound);
        for i in 0..MAX_KEYS_PER_PLUGIN {
            assert_eq!(r.set("alpha", &format!("k{}", i), json!(1)), OwnResult::Ok);
        }
        assert_eq!(r.set("alpha", "overflow", json!(1)), OwnResult::TooMany);
        let big = json!({"s": "x".repeat(MAX_PAYLOAD_BYTES + 1)});
        assert_eq!(r.set("alpha", "k0", big), OwnResult::PayloadTooLarge);
        assert_eq!(r.remove("alpha", "k0"), OwnResult::Ok);
        r.unload("alpha");
        assert_eq!(r.owner_count(), 0);
        assert_eq!(r.keys("alpha"), Vec::<String>::new());
        assert_eq!(crate::plugins::util::MAX_ENTRIES, 256);
    }

    #[test]
    fn snapshot_exposes_counts_not_private_values() {
        let mut r = OwnRegistry::new();
        r.set("alpha", "secret", json!({"token": "do-not-export"}));
        let s = r.snapshot();
        assert_eq!(s["total"], 1);
        assert_eq!(s["owners"][0]["keys"], 1);
        assert!(s.get("token").is_none());
    }
}
