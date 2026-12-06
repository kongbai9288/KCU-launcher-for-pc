//! 101: developer-facing example. Compile with `cargo test --test plugin_api_registry`.
//!
//! A plugin publishes its own API into the shared collection, asks whether
//! another API exists, invokes it, and adds a masking layer on a map seed.
use kcu_core::plugins::{ApiRegistry, CallOutcome, ComposedView, PluginApi, Probe};
use serde_json::{json, Value};

fn to_upper(v: &Value) -> Value {
    json!({ "text": v.get("text").and_then(Value::as_str).unwrap_or("").to_uppercase() })
}

fn add_one(v: &Value) -> Value {
    json!({ "n": v.get("n").and_then(Value::as_i64).unwrap_or(0) + 1 })
}

#[test]
fn developer_publishes_probes_invokes_and_masks_a_seed() {
    let mut registry = ApiRegistry::new();

    // Plugin "alpha" publishes two APIs of its own.
    let (upper_id, r1) = {
        let mut alpha = PluginApi::bind(&mut registry, "alpha").unwrap();
        let a = alpha.expose("upper", "1.0.0", to_upper, &["text"]);
        let _b = alpha.expose("increment", "1.2.0", add_one, &["math"]);
        a
    };
    assert!(r1.accepted());
    assert_eq!(upper_id, "plugin.alpha.upper");

    // Plugin "beta" asks whether APIs exist, without opening any project page.
    {
        let beta = PluginApi::bind(&mut registry, "beta").unwrap();
        assert_eq!(beta.ask("plugin.alpha.upper"), Probe::Present);
        assert_eq!(beta.ask_version("plugin.alpha.increment", "^1.0"), Probe::Present);
        assert_eq!(beta.ask_version("plugin.alpha.increment", ">=2.0"), Probe::VersionMismatch);
        assert_eq!(beta.ask("plugin.gamma.missing"), Probe::Absent);
        assert_eq!(beta.ask("core.locked.settings"), Probe::Locked);

        // Unified invocation through the collection.
        let out = beta.invoke("plugin.alpha.upper", &json!({ "text": "kcu" }));
        assert_eq!(out.outcome, CallOutcome::Ok);
        assert_eq!(out.value, json!({ "text": "KCU" }));
        assert_eq!(out.envelope.payload.get("api").and_then(Value::as_str), Some("plugin.alpha.upper"));
    }

    // A masking layer over the seed. The original seed value stays untouched.
    {
        let mut alpha = PluginApi::bind(&mut registry, "alpha").unwrap();
        assert!(alpha
            .cover("map.seed", "veil", 10, json!({ "label": "hidden", "tint": "grey" }))
            .code()
            == "ok");
    }
    let base = json!({ "seed": 20261207, "label": "origin" });
    let view: ComposedView = {
        let beta = PluginApi::bind(&mut registry, "beta").unwrap();
        beta.view("map.seed", &base)
    };
    assert_eq!(view.base, base);
    assert_eq!(view.base.get("seed").and_then(Value::as_i64), Some(20261207));
    assert_eq!(view.effective.get("seed").and_then(Value::as_i64), Some(20261207));
    assert_eq!(view.effective.get("label").and_then(Value::as_str), Some("hidden"));
    assert_eq!(view.layers.len(), 1);

    // Unloading a plugin drops both its APIs and its overlay layers.
    assert_eq!(registry.unregister_provider("alpha"), (2, 1));
    assert_eq!(registry.probe("plugin.alpha.upper", None), Probe::Absent);
}
