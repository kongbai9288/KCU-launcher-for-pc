//! 102: special model slots for translation and ranking.
//!
//! A slot is a reserved `model.*` id in the unified collection. The host
//! always ships a deterministic fallback that reports `pending_model` and
//! never invents a translation or a model score. A plugin may register its
//! own implementation and win the slot by priority; the loser stays listed.
use crate::core::mod_download::{disperse_suspects, translate_phase};
use crate::plugins::util::valid_id;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const SLOT_TRANSLATE: &str = "model.translate";
pub const SLOT_RANK: &str = "model.rank";
pub const MODEL_SLOTS: &[&str] = &[SLOT_TRANSLATE, SLOT_RANK];
pub const PENDING_MODEL: &str = "pending_model";
pub const READY_MODEL: &str = "ready_model";
pub const FALLBACK_RULE: &str = "deterministic_fallback";
pub const MAX_IMPLS_PER_SLOT: usize = 16;

pub type ModelFn = fn(&Value) -> Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelState {
    Pending,
    Ready,
}

impl ModelState {
    pub fn code(&self) -> &'static str {
        match self {
            ModelState::Pending => "pending",
            ModelState::Ready => "ready",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelResultCode {
    Ok,
    UnknownSlot,
    InvalidId,
    InvalidVersion,
    Duplicate,
    TooMany,
}

impl ModelResultCode {
    pub fn code(&self) -> &'static str {
        match self {
            ModelResultCode::Ok => "ok",
            ModelResultCode::UnknownSlot => "unknown_slot",
            ModelResultCode::InvalidId => "invalid_id",
            ModelResultCode::InvalidVersion => "invalid_version",
            ModelResultCode::Duplicate => "duplicate",
            ModelResultCode::TooMany => "too_many",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModelImpl {
    pub slot: String,
    pub provider: String,
    pub version: String,
    pub priority: i32,
    pub handler: ModelFn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOutcome {
    pub slot: String,
    pub state: ModelState,
    pub provider: Option<String>,
    pub value: Value,
}

/// Fallback for translation: keep the source text, expose the phase from the
/// 100 data layer, and mark the result pending. No translated text is made up.
pub fn fallback_translate(payload: &Value) -> Value {
    let above = payload.get("above_visible").and_then(Value::as_bool).unwrap_or(true);
    let ready = payload.get("model_ready").and_then(Value::as_bool).unwrap_or(false);
    let fast = payload.get("scroll_fast").and_then(Value::as_bool).unwrap_or(false);
    let phase = translate_phase(above, ready, fast);
    let task = payload.get("task").and_then(Value::as_str).unwrap_or("description");
    let text = payload.get("text").cloned().unwrap_or(Value::Null);
    json!({
        "phase": phase.code(),
        "task": task,
        "text": text,
        "translation": Value::Null,
        "state": PENDING_MODEL,
    })
}

/// Fallback for ranking: deterministic score-desc / id-asc order, plus the
/// 100 suspect-dispersion step when there is room to spread them out.
pub fn fallback_rank(payload: &Value) -> Value {
    let empty = Vec::new();
    let items = payload.get("items").and_then(Value::as_array).unwrap_or(&empty);
    let mut rows: Vec<(&str, i64, bool)> = Vec::new();
    for it in items {
        if let Some(id) = it.get("id").and_then(Value::as_str) {
            let score = it.get("score").and_then(Value::as_i64).unwrap_or(0);
            let suspect = it.get("suspect").and_then(Value::as_bool).unwrap_or(false);
            rows.push((id, score, suspect));
        }
    }
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let ids: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let suspects: Vec<bool> = rows.iter().map(|r| r.2).collect();
    let any_suspect = suspects.iter().any(|s| *s);
    let can_spread = rows.len() >= 3 && suspects.iter().filter(|s| **s).count() <= rows.len() / 2;
    let ordered: Vec<&str> = if any_suspect && can_spread {
        disperse_suspects(&ids, &suspects)
    } else {
        ids
    };
    json!({
        "items": ordered,
        "state": PENDING_MODEL,
        "rule": FALLBACK_RULE,
        "dispersed": any_suspect && can_spread,
    })
}

pub fn fallback_for(slot: &str) -> Option<ModelFn> {
    match slot {
        SLOT_TRANSLATE => Some(fallback_translate),
        SLOT_RANK => Some(fallback_rank),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelRegistry {
    impls: BTreeMap<String, Vec<ModelImpl>>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        slot: &str,
        provider: &str,
        version: &str,
        priority: i32,
        handler: ModelFn,
    ) -> ModelResultCode {
        if !MODEL_SLOTS.contains(&slot) {
            return ModelResultCode::UnknownSlot;
        }
        if !valid_id(provider) {
            return ModelResultCode::InvalidId;
        }
        if semver::Version::parse(version).is_err() {
            return ModelResultCode::InvalidVersion;
        }
        let list = self.impls.entry(slot.to_string()).or_default();
        if list.len() >= MAX_IMPLS_PER_SLOT {
            return ModelResultCode::TooMany;
        }
        if list.iter().any(|m| m.provider == provider) {
            return ModelResultCode::Duplicate;
        }
        list.push(ModelImpl {
            slot: slot.to_string(),
            provider: provider.to_string(),
            version: version.to_string(),
            priority,
            handler,
        });
        ModelResultCode::Ok
    }

    pub fn state(&self, slot: &str) -> ModelState {
        if self.impls.get(slot).is_some_and(|v| !v.is_empty()) {
            ModelState::Ready
        } else {
            ModelState::Pending
        }
    }

    pub fn providers(&self, slot: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .impls
            .get(slot)
            .map(|l| l.iter().map(|m| m.provider.clone()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    pub fn invoke(&self, slot: &str, payload: &Value) -> ModelOutcome {
        if !MODEL_SLOTS.contains(&slot) {
            return ModelOutcome {
                slot: slot.to_string(),
                state: ModelState::Pending,
                provider: None,
                value: json!({ "error": "unknown_slot", "state": PENDING_MODEL }),
            };
        }
        let mut best: Option<&ModelImpl> = None;
        if let Some(list) = self.impls.get(slot) {
            for m in list {
                let better = match best {
                    None => true,
                    Some(cur) => {
                        m.priority > cur.priority
                            || (m.priority == cur.priority && m.provider < cur.provider)
                    }
                };
                if better {
                    best = Some(m);
                }
            }
        }
        match best {
            Some(m) => ModelOutcome {
                slot: slot.to_string(),
                state: ModelState::Ready,
                provider: Some(m.provider.clone()),
                value: (m.handler)(payload),
            },
            None => ModelOutcome {
                slot: slot.to_string(),
                state: ModelState::Pending,
                provider: None,
                value: fallback_for(slot).map(|f| f(payload)).unwrap_or(Value::Null),
            },
        }
    }

    pub fn unload(&mut self, provider: &str) -> usize {
        let mut removed = 0usize;
        for list in self.impls.values_mut() {
            let n = list.len();
            list.retain(|m| m.provider != provider);
            removed += n - list.len();
        }
        self.impls.retain(|_, v| !v.is_empty());
        removed
    }

    pub fn snapshot(&self) -> Value {
        let slots: Vec<Value> = MODEL_SLOTS
            .iter()
            .map(|s| {
                json!({
                    "slot": s,
                    "state": self.state(s).code(),
                    "providers": self.providers(s),
                })
            })
            .collect();
        json!({ "slots": slots, "max_impls": MAX_IMPLS_PER_SLOT })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_translate(v: &Value) -> Value {
        json!({ "translation": v.get("text").cloned().unwrap_or(Value::Null), "state": READY_MODEL })
    }

    fn real_rank(v: &Value) -> Value {
        let n = v.get("items").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        json!({ "count": n, "state": READY_MODEL, "model": "my-ranker" })
    }

    #[test]
    fn slots_start_pending_and_never_invent_a_translation() {
        let m = ModelRegistry::new();
        assert_eq!(m.state(SLOT_TRANSLATE), ModelState::Pending);
        assert_eq!(m.state(SLOT_RANK), ModelState::Pending);
        let out = m.invoke(SLOT_TRANSLATE, &json!({"text": "hello", "task": "description"}));
        assert_eq!(out.state, ModelState::Pending);
        assert_eq!(out.value["state"], PENDING_MODEL);
        assert!(out.value.get("translation").unwrap().is_null());
        assert_eq!(out.value["text"], "hello");
        assert_eq!(out.value["phase"], "english_first");
    }

    #[test]
    fn translate_follows_the_100_phase_machine() {
        let fast = fallback_translate(&json!({"text": "x", "scroll_fast": true}));
        assert_eq!(fast["phase"], "direct_show");
        let above_hidden = fallback_translate(&json!({"text": "x", "above_visible": false}));
        assert_eq!(above_hidden["phase"], "direct_show");
        let ready = fallback_translate(&json!({"text": "x", "model_ready": true}));
        assert_eq!(ready["phase"], "skeleton_pending");
        assert_eq!(ready["state"], PENDING_MODEL);
    }

    #[test]
    fn rank_fallback_is_deterministic_and_disperses_suspects() {
        let payload = json!({"items": [
            {"id": "c", "score": 1, "suspect": false},
            {"id": "a", "score": 9, "suspect": true},
            {"id": "b", "score": 5, "suspect": false},
            {"id": "d", "score": 3, "suspect": false}
        ]});
        let out = fallback_rank(&payload);
        assert_eq!(out["state"], PENDING_MODEL);
        assert_eq!(out["rule"], FALLBACK_RULE);
        assert_eq!(out["dispersed"], true);
        let ids: Vec<&str> = out["items"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(ids.len(), 4);
        assert!(ids.contains(&"a"));
        let plain = fallback_rank(&json!({"items": [
            {"id": "z", "score": 1}, {"id": "y", "score": 3}
        ]}));
        assert_eq!(plain["items"], json!(["y", "z"]));
        assert_eq!(plain["dispersed"], false);
    }

    #[test]
    fn plugin_impl_wins_by_priority_and_state_becomes_ready() {
        let mut m = ModelRegistry::new();
        assert_eq!(m.register(SLOT_TRANSLATE, "low", "1.0.0", 10, real_rank), ModelResultCode::Ok);
        assert_eq!(m.register(SLOT_TRANSLATE, "high", "2.0.0", 99, real_translate), ModelResultCode::Ok);
        assert_eq!(m.state(SLOT_TRANSLATE), ModelState::Ready);
        assert_eq!(m.providers(SLOT_TRANSLATE), vec!["high", "low"]);
        let out = m.invoke(SLOT_TRANSLATE, &json!({"text": "hello"}));
        assert_eq!(out.state, ModelState::Ready);
        assert_eq!(out.provider, Some("high".to_string()));
        assert_eq!(out.value["translation"], "hello");
        assert_eq!(out.value["state"], READY_MODEL);
    }

    #[test]
    fn registration_validation_and_unload() {
        let mut m = ModelRegistry::new();
        assert_eq!(m.register("model.unknown", "p", "1.0.0", 0, real_rank), ModelResultCode::UnknownSlot);
        assert_eq!(m.register(SLOT_RANK, "p", "bad", 0, real_rank), ModelResultCode::InvalidVersion);
        assert_eq!(m.register(SLOT_RANK, "p", "1.0.0", 0, real_rank), ModelResultCode::Ok);
        assert_eq!(m.register(SLOT_RANK, "p", "1.0.1", 1, real_rank), ModelResultCode::Duplicate);
        assert_eq!(m.invoke("model.unknown", &json!({})).value["error"], "unknown_slot");
        assert_eq!(m.unload("p"), 1);
        assert_eq!(m.state(SLOT_RANK), ModelState::Pending);
        assert_eq!(m.snapshot()["slots"].as_array().map(|v| v.len()), Some(2));
        assert_eq!(crate::plugins::util::MAX_ENTRIES, 256);
    }
}
