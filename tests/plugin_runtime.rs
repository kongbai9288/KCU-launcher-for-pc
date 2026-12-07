//! 102: end-to-end developer example.
//!
//! Two plugins publish APIs into the unified collection, exchange directed
//! messages, share a published registry key, stack a window overlay, ship
//! their own locale pack, call a vendored host capability, replace a model
//! slot, and drive the whole thing from the CLI.
use kcu_core::plugins::cli::run as cli_run;
use kcu_core::plugins::models::{SLOT_RANK, SLOT_TRANSLATE};
use kcu_core::plugins::{
    I18nResult, ModelResultCode, ModelState, OwnResult, PluginRuntime, Probe, SendOutcome,
    WindowResult, CLI_COMMANDS,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn double(v: &Value) -> Value {
    json!({ "n": v.get("n").and_then(Value::as_i64).unwrap_or(0) * 2 })
}

fn passthrough(v: &Value) -> Value {
    v.clone()
}

fn real_translator(v: &Value) -> Value {
    json!({
        "translation": v.get("text").cloned().unwrap_or(Value::Null),
        "state": "ready_model",
        "model": "my-translator",
    })
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn two_plugins_runtime_cli_and_models_end_to_end() {
    let mut rt = PluginRuntime::new();

    // Host capabilities and special model slots are visible in the shared
    // collection before any plugin registers anything.
    assert_eq!(rt.apis.probe("host.uuid.v5", None), Probe::Present);
    assert_eq!(rt.apis.probe(SLOT_TRANSLATE, None), Probe::Present);
    assert_eq!(rt.apis.probe(SLOT_RANK, None), Probe::Present);
    assert_eq!(rt.models.state(SLOT_TRANSLATE), ModelState::Pending);

    // --- plugin alpha publishes everything it owns -------------------------
    {
        let mut alpha = rt.bind("alpha").unwrap();
        let (id, res) = alpha.expose("double", "1.0.0", double, &["math"]);
        assert_eq!(id, "plugin.alpha.double");
        assert!(res.accepted());

        assert_eq!(alpha.own_set("seed", json!({"v": 20261207})), OwnResult::Ok);
        assert_eq!(alpha.publish_key("seed"), OwnResult::Ok);
        assert_eq!(
            alpha.cover_window("host.main", "veil", 10, [0, 0, 800, 600], 70, true, json!({})),
            WindowResult::Ok
        );
        assert_eq!(alpha.cover_seed("map.seed", "mask", 5, json!({"label": "hidden"})).code(), "ok");

        let mut pack = BTreeMap::new();
        pack.insert("plugin.alpha.title".to_string(), "标题".to_string());
        assert_eq!(alpha.i18n_register("zh-CN", &pack), I18nResult::Ok);
        assert_eq!(alpha.t("zh-CN", "plugin.alpha.title").text, "标题");

        assert_eq!(alpha.register_model(SLOT_TRANSLATE, "1.0.0", 50, real_translator), ModelResultCode::Ok);
        assert_eq!(alpha.model_state(SLOT_TRANSLATE), ModelState::Ready);

        alpha.depends_on("plugin.beta.tool");
        assert!(!alpha.ready());
    }

    // --- plugin beta discovers, invokes, sends and is granted a capability -
    {
        let mut beta = rt.bind("beta").unwrap();
        beta.expose("tool", "1.0.0", passthrough, &[]);
        assert_eq!(beta.ask("plugin.alpha.double"), Probe::Present);
        assert_eq!(beta.ask_version("plugin.alpha.double", "^1.0"), Probe::Present);
        assert_eq!(beta.ask("plugin.gamma.missing"), Probe::Absent);
        assert_eq!(beta.ask("core.locked.settings"), Probe::Locked);

        let out = beta.invoke("plugin.alpha.double", &json!({"n": 21}));
        assert_eq!(out.code, "ok");
        assert_eq!(out.value, json!({"n": 42}));

        assert_eq!(beta.send("alpha", &json!({"hi": true})), SendOutcome::Delivered);
        assert_eq!(beta.send_dedup("alpha", &json!({"hi": true}), "k1"), SendOutcome::Delivered);
        assert_eq!(beta.send_dedup("alpha", &json!({"hi": true}), "k1"), SendOutcome::Duplicate);

        assert_eq!(beta.call_host("host.uuid.v5", &json!({"name": "seed"})).code, "permission_denied");
    }
    assert!(rt.grant("beta", "host.uuid.v5"));
    {
        let mut beta = rt.bind("beta").unwrap();
        let uuid_call = beta.call_host("host.uuid.v5", &json!({"name": "seed"}));
        assert_eq!(uuid_call.code, "ok");
        assert_eq!(uuid_call.value["uuid"], kcu_core::core::envelope::derive_id("seed"));
        assert_eq!(beta.read_shared("alpha", "seed"), Some(json!({"v": 20261207})));
        assert_eq!(beta.window_view("host.main").top, Some("veil".to_string()));
        let seed_view = beta.view_seed("map.seed", &json!({"seed": 20261207}));
        assert_eq!(seed_view.base["seed"], 20261207);
        assert_eq!(seed_view.effective["label"], "hidden");
        assert_eq!(beta.t("zh-CN", "plugin.alpha.title").text, "标题");

        let translated = beta.model(SLOT_TRANSLATE, &json!({"text": "hello"}));
        assert_eq!(translated.value["state"], "ready_model");
        assert_eq!(translated.value["translation"], "hello");
        let ranked = beta.model(SLOT_RANK, &json!({"items": [
            {"id": "a", "score": 2}, {"id": "b", "score": 9}
        ]}));
        assert_eq!(ranked.value["state"], "pending_model");
        assert_eq!(ranked.value["items"], json!(["b", "a"]));
    }

    // --- directed reply, alias, blacklist, subscription -------------------
    {
        let mut alpha = rt.bind("alpha").unwrap();
        assert_eq!(alpha.poll().len(), 2);
        assert_eq!(alpha.reply(&json!({"back": true})), Some(SendOutcome::Delivered));
        assert!(alpha.deny("beta"));
        alpha.set_alias("ui", "plugin.ui.main");
        assert_eq!(alpha.send("@ui", &json!({"alias": true})), SendOutcome::Delivered);
    }
    {
        let mut beta = rt.bind("beta").unwrap();
        assert_eq!(beta.invoke("plugin.alpha.double", &json!({"n": 1})).code, "blocked");
        assert_eq!(beta.send("plugin.ui.main", &json!({"x": 1})), SendOutcome::Delivered);
        assert!(beta.subscribe("tick"));
    }
    assert_eq!(rt.bus.inbox_len("plugin.ui.main"), 2);
    {
        let mut alpha = rt.bind("alpha").unwrap();
        assert!(alpha.allow("beta"));
        let out = alpha.broadcast("tick", &json!({"t": 1}));
        assert_eq!(out.len(), 1);
        assert!(out[0].1.delivered());
    }
    {
        let mut beta = rt.bind("beta").unwrap();
        assert_eq!(beta.invoke("plugin.alpha.double", &json!({"n": 2})).code, "ok");
        assert!(beta.ready());
        assert!(alpha_ready(&rt));
    }

    // --- CLI drives the same runtime ---------------------------------------
    let help = cli_run(&mut rt, &args(&["help"]));
    assert!(help.ok);
    assert_eq!(help.output["commands"].as_array().map(|v| v.len()), Some(CLI_COMMANDS.len()));
    assert_eq!(cli_run(&mut rt, &args(&["probe", "host.uuid.v5"])).output["probe"], "present");
    let host = cli_run(&mut rt, &args(&["call-host", "host.semver.matches", "{\"version\":\"1.2.3\",\"req\":\"^1\"}"]));
    assert_eq!(host.output["code"], "ok");
    let pending = cli_run(&mut rt, &args(&["model", "invoke", "model.rank", "{\"items\":[]}"]));
    assert_eq!(pending.output["value"]["state"], "pending_model");
    let sent = cli_run(&mut rt, &args(&["send", "cli", "beta", "{\"from_cli\":true}"]));
    assert_eq!(sent.output["outcome"], "delivered");
    let polled = cli_run(&mut rt, &args(&["poll", "beta"]));
    assert!(polled.output["messages"].as_array().unwrap().len() >= 2);
    let dump = cli_run(&mut rt, &args(&["dump"]));
    assert!(dump.output["dump"]["apis"].as_array().unwrap().len() >= 8);
    assert_eq!(dump.output["dump"]["models"]["slots"].as_array().map(|v| v.len()), Some(2));

    // --- unload removes all traces ------------------------------------------
    rt.unload("alpha");
    assert_eq!(rt.apis.probe("plugin.alpha.double", None), Probe::Absent);
    assert_eq!(rt.own.owner_count(), 0);
    assert_eq!(rt.windows.count("host.main"), 0);
    assert_eq!(rt.models.state(SLOT_TRANSLATE), ModelState::Pending);
    assert!(rt.read_shared("alpha", "seed").is_none());
}

fn alpha_ready(rt: &PluginRuntime) -> bool {
    rt.ready("alpha")
}
