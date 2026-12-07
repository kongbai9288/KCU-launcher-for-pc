//! 102: command-line front door for the plugin runtime.
//!
//! Pure dispatch over `PluginRuntime`: no global state, no filesystem access.
//! The binary in `src/bin/` is a thin wrapper around `run`.
use crate::plugins::manifest::{
    contract_snapshot, negotiate, parse_abi_descriptor, parse_manifest,
    parse_rank_request, parse_translate_request, pending_rank, pending_translate,
    ABI_VERSION,
};
use crate::lightweight::kcu_login_lock::{
    kcu_login_digest, kcu_login_fingerprint, kcu_login_hmac_tag, kcu_login_signature,
    KcuLoginDecision, KcuLoginGuard, KcuLoginProof, KCU_LOGIN_PAGE_V1,
};
use crate::plugins::models::MODEL_SLOTS;
use crate::plugins::runtime::PluginRuntime;
use crate::plugins::util::CLI_SENDER;
use serde_json::{json, Value};

pub const CLI_COMMANDS: &[&str] = &[
    "help", "list-apis", "probe", "call", "call-host", "grant", "send",
    "broadcast", "subscribe", "poll", "blacklist", "alias", "own", "window",
    "i18n", "model", "depends", "ready", "unload", "dump",
    "manifest", "abi", "contract", "login-lock",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliResult {
    pub ok: bool,
    pub output: Value,
}

fn ok(v: Value) -> CliResult {
    CliResult { ok: true, output: v }
}

fn err(reason: &str, cmd: &str) -> CliResult {
    CliResult {
        ok: false,
        output: json!({ "ok": false, "error": reason, "cmd": cmd }),
    }
}

fn arg<'a>(args: &'a [String], i: usize) -> Option<&'a str> {
    args.get(i).map(|s| s.as_str())
}

fn parse(s: &str) -> Result<Value, ()> {
    serde_json::from_str::<Value>(s).map_err(|_| ())
}

fn rect_of(v: &Value) -> Option<[i32; 4]> {
    let a = v.get("rect").and_then(Value::as_array)?;
    if a.len() != 4 {
        return None;
    }
    let mut out = [0i32; 4];
    for (i, x) in a.iter().enumerate() {
        out[i] = x.as_i64()? as i32;
    }
    Some(out)
}

pub fn run(rt: &mut PluginRuntime, args: &[String]) -> CliResult {
    let Some(cmd) = arg(args, 0) else {
        return ok(json!({ "ok": true, "commands": CLI_COMMANDS }));
    };
    match cmd {
        "help" => ok(json!({ "ok": true, "commands": CLI_COMMANDS })),
        "list-apis" => {
            let apis = rt.apis.list("");
            ok(json!({ "ok": true, "apis": apis, "count": apis.len() }))
        }
        "probe" => {
            let Some(id) = arg(args, 1) else { return err("usage: probe <id>", cmd) };
            ok(json!({ "ok": true, "id": id, "probe": rt.apis.probe(id, None).code() }))
        }
        "call" | "call-host" => {
            let (Some(id), Some(raw)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: call <id> <json>", cmd);
            };
            let Ok(payload) = parse(raw) else { return err("bad_json", cmd) };
            let out = rt.invoke(CLI_SENDER, id, &payload);
            ok(json!({ "ok": out.code == "ok", "code": out.code, "value": out.value }))
        }
        "grant" => {
            let (Some(plugin), Some(api)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: grant <plugin> <api>", cmd);
            };
            let granted = rt.grant(plugin, api);
            ok(json!({ "ok": granted, "plugin": plugin, "api": api }))
        }
        "send" => {
            let (Some(from), Some(to), Some(raw)) = (arg(args, 1), arg(args, 2), arg(args, 3)) else {
                return err("usage: send <from> <to> <json>", cmd);
            };
            let Ok(payload) = parse(raw) else { return err("bad_json", cmd) };
            let outcome = rt.bus.send(from, to, &payload);
            ok(json!({ "ok": outcome.delivered(), "outcome": outcome.code(), "from": from, "to": to }))
        }
        "broadcast" => {
            let (Some(from), Some(topic), Some(raw)) = (arg(args, 1), arg(args, 2), arg(args, 3)) else {
                return err("usage: broadcast <from> <topic> <json>", cmd);
            };
            let Ok(payload) = parse(raw) else { return err("bad_json", cmd) };
            let out = rt.bus.broadcast(from, topic, &payload);
            let rows: Vec<Value> = out
                .iter()
                .map(|(to, o)| json!({ "to": to, "outcome": o.code() }))
                .collect();
            ok(json!({ "ok": true, "delivered": rows }))
        }
        "subscribe" => {
            let (Some(plugin), Some(topic)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: subscribe <plugin> <topic>", cmd);
            };
            ok(json!({ "ok": rt.bus.subscribe(plugin, topic), "plugin": plugin, "topic": topic }))
        }
        "poll" => {
            let Some(plugin) = arg(args, 1) else { return err("usage: poll <plugin>", cmd) };
            let rows: Vec<Value> = rt
                .bus
                .poll(plugin)
                .iter()
                .map(|m| {
                    json!({
                        "from": m.from,
                        "to": m.to,
                        "topic": m.topic,
                        "payload": m.payload,
                        "request_id": m.envelope.request_id,
                    })
                })
                .collect();
            ok(json!({ "ok": true, "plugin": plugin, "messages": rows }))
        }
        "blacklist" => {
            let (Some(op), Some(owner)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: blacklist <add|remove|list|global> <owner> [who]", cmd);
            };
            match op {
                "add" | "global" => {
                    let Some(who) = arg(args, 3) else { return err("missing who", cmd) };
                    let okv = if op == "global" {
                        rt.bus.global_deny(who)
                    } else {
                        rt.bus.deny(owner, who)
                    };
                    ok(json!({ "ok": okv, "op": op, "owner": owner, "who": who }))
                }
                "remove" => {
                    let Some(who) = arg(args, 3) else { return err("missing who", cmd) };
                    ok(json!({ "ok": rt.bus.allow(owner, who), "op": op, "owner": owner, "who": who }))
                }
                "list" => ok(json!({
                    "ok": true,
                    "owner": owner,
                    "blocked": rt.bus.blacklist_of(owner),
                    "global": rt.bus.global_blacklist(),
                })),
                _ => err("unknown_blacklist_op", cmd),
            }
        }
        "alias" => {
            let (Some(owner), Some(alias), Some(target)) = (arg(args, 1), arg(args, 2), arg(args, 3)) else {
                return err("usage: alias <owner> <alias> <target>", cmd);
            };
            ok(json!({ "ok": rt.bus.set_alias(owner, alias, target) }))
        }
        "own" => {
            let (Some(op), Some(owner)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: own <set|get|keys|publish|read> <owner> [key] [json]", cmd);
            };
            if op == "keys" {
                return ok(json!({ "ok": true, "keys": rt.own.keys(owner) }));
            }
            let Some(key) = arg(args, 3) else { return err("missing key", cmd) };
            match op {
                "set" => {
                    let Some(raw) = arg(args, 4) else { return err("missing json", cmd) };
                    let Ok(v) = parse(raw) else { return err("bad_json", cmd) };
                    ok(json!({ "ok": true, "result": rt.own.set(owner, key, v).code() }))
                }
                "get" => ok(json!({ "ok": true, "value": rt.own.get(owner, key).cloned() })),
                "publish" => ok(json!({ "ok": true, "result": rt.own.publish(owner, key).code() })),
                "read" => ok(json!({ "ok": true, "value": rt.read_shared(owner, key).cloned() })),
                _ => err("unknown_own_op", cmd),
            }
        }
        "window" => {
            let Some(op) = arg(args, 1) else { return err("usage: window <add|view|count>", cmd) };
            match op {
                "add" => {
                    let Some(raw) = arg(args, 2) else { return err("missing json", cmd) };
                    let Ok(v) = parse(raw) else { return err("bad_json", cmd) };
                    let (Some(window), Some(layer), Some(provider)) = (
                        v.get("window").and_then(Value::as_str),
                        v.get("layer").and_then(Value::as_str),
                        v.get("provider").and_then(Value::as_str),
                    ) else { return err("missing_field", cmd) };
                    let Some(rect) = rect_of(&v) else { return err("bad_rect", cmd) };
                    let z = v.get("z").and_then(Value::as_i64).unwrap_or(0) as i32;
                    let opacity = v.get("opacity").and_then(Value::as_u64).unwrap_or(100) as u8;
                    let click = v.get("click_through").and_then(Value::as_bool).unwrap_or(false);
                    let payload = v.get("payload").cloned().unwrap_or(json!({}));
                    let r = rt.windows.add(window, layer, provider, z, rect, opacity, click, payload);
                    ok(json!({ "ok": r.code() == "ok", "result": r.code() }))
                }
                "view" => {
                    let Some(window) = arg(args, 2) else { return err("missing window", cmd) };
                    let view = rt.windows.compose(window);
                    ok(json!({ "ok": true, "window": window, "top": view.top, "layers": view.layers.len() }))
                }
                "count" => {
                    let Some(window) = arg(args, 2) else { return err("missing window", cmd) };
                    ok(json!({ "ok": true, "window": window, "layers": rt.windows.count(window) }))
                }
                _ => err("unknown_window_op", cmd),
            }
        }
        "i18n" => {
            let Some(op) = arg(args, 1) else { return err("usage: i18n <set|get|packs>", cmd) };
            match op {
                "set" => {
                    let (Some(owner), Some(locale), Some(key), Some(text)) =
                        (arg(args, 2), arg(args, 3), arg(args, 4), arg(args, 5)) else {
                        return err("usage: i18n set <owner> <locale> <key> <text>", cmd);
                    };
                    let mut pack = std::collections::BTreeMap::new();
                    pack.insert(key.to_string(), text.to_string());
                    ok(json!({ "ok": true, "result": rt.i18n.register_pack(owner, locale, &pack).code() }))
                }
                "get" => {
                    let (Some(locale), Some(key)) = (arg(args, 2), arg(args, 3)) else {
                        return err("usage: i18n get <locale> <key>", cmd);
                    };
                    let t = rt.i18n.translate(locale, key);
                    ok(json!({ "ok": true, "text": t.text, "source": t.source }))
                }
                "packs" => ok(json!({ "ok": true, "i18n": rt.i18n.snapshot() })),
                _ => err("unknown_i18n_op", cmd),
            }
        }
        "model" => {
            let Some(op) = arg(args, 1) else { return err("usage: model <slots|state|invoke|providers>", cmd) };
            match op {
                "slots" => ok(json!({ "ok": true, "slots": MODEL_SLOTS })),
                "state" => {
                    let Some(slot) = arg(args, 2) else { return err("missing slot", cmd) };
                    ok(json!({ "ok": true, "slot": slot, "state": rt.models.state(slot).code() }))
                }
                "providers" => {
                    let Some(slot) = arg(args, 2) else { return err("missing slot", cmd) };
                    ok(json!({ "ok": true, "slot": slot, "providers": rt.models.providers(slot) }))
                }
                "invoke" => {
                    let (Some(slot), Some(raw)) = (arg(args, 2), arg(args, 3)) else {
                        return err("usage: model invoke <slot> <json>", cmd);
                    };
                    let Ok(payload) = parse(raw) else { return err("bad_json", cmd) };
                    let out = rt.invoke(CLI_SENDER, slot, &payload);
                    ok(json!({ "ok": true, "code": out.code, "value": out.value }))
                }
                _ => err("unknown_model_op", cmd),
            }
        }
        "depends" => {
            let (Some(plugin), Some(api)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: depends <plugin> <api>", cmd);
            };
            rt.depends_on(plugin, api);
            ok(json!({ "ok": true, "plugin": plugin, "api": api }))
        }
        "ready" => {
            let Some(plugin) = arg(args, 1) else { return err("usage: ready <plugin>", cmd) };
            ok(json!({ "ok": true, "plugin": plugin, "ready": rt.ready(plugin) }))
        }
        "unload" => {
            let Some(plugin) = arg(args, 1) else { return err("usage: unload <plugin>", cmd) };
            rt.unload(plugin);
            ok(json!({ "ok": true, "plugin": plugin, "unloaded": true }))
        }
        "dump" => ok(json!({ "ok": true, "dump": rt.dump() })),
        "manifest" => {
            let Some(op) = arg(args, 1) else { return err("usage: manifest <validate|fields>", cmd) };
            match op {
                "fields" => ok(json!({ "ok": true, "contract": contract_snapshot() })),
                "validate" => {
                    let Some(raw) = arg(args, 2) else { return err("missing json", cmd) };
                    match parse_manifest(raw) {
                        Ok(m) => ok(json!({ "ok": true, "code": "ok", "manifest": m.snapshot() })),
                        Err(e) => CliResult {
                            ok: false,
                            output: json!({ "ok": false, "code": e.code.code(), "field": e.field }),
                        },
                    }
                }
                _ => err("unknown_manifest_op", cmd),
            }
        }
        "abi" => {
            let Some(op) = arg(args, 1) else { return err("usage: abi <negotiate|fields>", cmd) };
            match op {
                "fields" => ok(json!({ "ok": true, "contract": contract_snapshot() })),
                "negotiate" => {
                    let Some(raw) = arg(args, 2) else { return err("missing json", cmd) };
                    let Ok(v) = parse(raw) else { return err("bad_json", cmd) };
                    let host_abi = v.get("host_abi").and_then(Value::as_u64).unwrap_or(ABI_VERSION as u64) as u32;
                    match parse_abi_descriptor(&v) {
                        Ok(d) => {
                            let n = negotiate(host_abi, &d);
                            ok(json!({ "ok": n.accepted(), "code": n.code(), "host_abi": host_abi }))
                        }
                        Err(n) => CliResult {
                            ok: false,
                            output: json!({ "ok": false, "code": n.code() }),
                        },
                    }
                }
                _ => err("unknown_abi_op", cmd),
            }
        }
        "contract" => {
            let (Some(op), Some(raw)) = (arg(args, 1), arg(args, 2)) else {
                return err("usage: contract <translate|rank> <json>", cmd);
            };
            let Ok(v) = parse(raw) else { return err("bad_json", cmd) };
            match op {
                "translate" => match parse_translate_request(&v) {
                    Ok(r) => ok(json!({ "ok": true, "value": pending_translate(&r) })),
                    Err(e) => CliResult {
                        ok: false,
                        output: json!({ "ok": false, "code": e.code, "field": e.field }),
                    },
                },
                "rank" => match parse_rank_request(&v) {
                    Ok(r) => ok(json!({ "ok": true, "value": pending_rank(&r) })),
                    Err(e) => CliResult {
                        ok: false,
                        output: json!({ "ok": false, "code": e.code, "field": e.field }),
                    },
                },
                _ => err("unknown_contract_op", cmd),
            }
        }
        "login-lock" => {
            let Some(op) = arg(args, 1) else {
                return err("usage: login-lock <status|verify|selftest|fields>", cmd);
            };
            match op {
                "status" => ok(KcuLoginGuard::new().status()),
                "fields" => ok(KcuLoginGuard::contract_snapshot()),
                "verify" => {
                    let Some(raw) = arg(args, 2) else { return err("missing page hex", cmd) };
                    let Ok(page) = hex::decode(raw) else { return err("bad page hex", cmd) };
                    let d = KcuLoginGuard::new().verify_page(&page, &KcuLoginProof::None);
                    ok(json!({
                        "ok": d.allowed(),
                        "code": d.code(),
                        "digest": kcu_login_digest(&page),
                    }))
                }
                "selftest" => {
                    let page = b"KCU Launcher / login page v2\nbrand=KCU\n".to_vec();
                    let key: Vec<u8> = (0u8..32).collect();
                    let fp = kcu_login_fingerprint(&key);
                    let mut g = KcuLoginGuard::with_trusted(fp, [0u8; 32]);
                    let builtin = KcuLoginGuard::new()
                        .verify_page(KCU_LOGIN_PAGE_V1, &KcuLoginProof::None);
                    let no_proof = g.verify_page(&page, &KcuLoginProof::None);
                    let mut other = key.clone();
                    other[0] ^= 1;
                    let wrong_key = g.verify_page(
                        &page,
                        &KcuLoginProof::Symmetric {
                            key_hex: hex::encode(&other),
                            tag_hex: kcu_login_hmac_tag(&other, &page),
                        },
                    );
                    let owner = g.replace_page(
                        &page,
                        &KcuLoginProof::Symmetric {
                            key_hex: hex::encode(&key),
                            tag_hex: kcu_login_hmac_tag(&key, &page),
                        },
                    );
                    let (pk, sig) = kcu_login_signature(&[7u8; 32], &page).unwrap_or_default();
                    let mut trusted_pk = [0u8; 32];
                    for (i, b) in pk.iter().take(32).enumerate() {
                        trusted_pk[i] = *b;
                    }
                    let mut ga = KcuLoginGuard::with_trusted([0u8; 32], trusted_pk);
                    let ed25519 = ga.verify_page(
                        &page,
                        &KcuLoginProof::Asymmetric {
                            public_key_hex: hex::encode(&pk),
                            signature_hex: hex::encode(&sig),
                        },
                    );
                    let default_denied = KcuLoginGuard::new()
                        .verify_page(&page, &KcuLoginProof::None);
                    ok(json!({
                        "ok": true,
                        "isolated_instance": true,
                        "production_guard_untouched": true,
                        "cases": {
                            "builtin": builtin.code(),
                            "replacement_without_key": no_proof.code(),
                            "wrong_key": wrong_key.code(),
                            "owner_symmetric_key": owner.code(),
                            "owner_ed25519_key": ed25519.code(),
                        },
                        "default_guard_replacement": default_denied.code(),
                    }))
                }
                _ => err("unknown_login_lock_op", cmd),
            }
        }
        _ => err("unknown_command", cmd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn help_and_unknown_command() {
        let mut rt = PluginRuntime::new();
        let h = run(&mut rt, &a(&["help"]));
        assert!(h.ok);
        assert_eq!(h.output["commands"].as_array().map(|v| v.len()), Some(CLI_COMMANDS.len()));
        let u = run(&mut rt, &a(&["nope"]));
        assert!(!u.ok);
        assert_eq!(u.output["error"], "unknown_command");
        assert!(run(&mut rt, &[]).ok);
    }

    #[test]
    fn list_apis_probe_and_call_host_uuid() {
        let mut rt = PluginRuntime::new();
        let l = run(&mut rt, &a(&["list-apis"]));
        assert!(l.output["count"].as_u64().unwrap() >= 7);
        let p = run(&mut rt, &a(&["probe", "host.uuid.v5"]));
        assert_eq!(p.output["probe"], "present");
        let c = run(&mut rt, &a(&["call-host", "host.uuid.v5", "{\"name\":\"seed\"}"]));
        assert!(c.ok);
        assert_eq!(c.output["code"], "ok");
        assert_eq!(c.output["value"]["uuid"], crate::core::envelope::derive_id("seed"));
        let bad = run(&mut rt, &a(&["call", "x", "not-json"]));
        assert!(!bad.ok);
        assert_eq!(bad.output["error"], "bad_json");
    }

    #[test]
    fn grant_and_call_from_plugin_context() {
        let mut rt = PluginRuntime::new();
        assert!(run(&mut rt, &a(&["grant", "alpha", "host.semver.matches"])).ok);
        let out = rt.invoke("alpha", "host.semver.matches", &json!({"version":"1.2.3","req":"^1"}));
        assert_eq!(out.code, "ok");
        let denied = rt.invoke("beta", "host.semver.matches", &json!({}));
        assert_eq!(denied.code, "permission_denied");
    }

    #[test]
    fn send_poll_subscribe_broadcast_and_blacklist() {
        let mut rt = PluginRuntime::new();
        assert!(run(&mut rt, &a(&["send", "alpha", "beta", "{\"n\":1}"])).ok);
        let p = run(&mut rt, &a(&["poll", "beta"]));
        assert_eq!(p.output["messages"].as_array().map(|v| v.len()), Some(1));
        assert_eq!(p.output["messages"][0]["from"], "alpha");
        run(&mut rt, &a(&["subscribe", "beta", "tick"]));
        run(&mut rt, &a(&["subscribe", "gamma", "tick"]));
        let b = run(&mut rt, &a(&["broadcast", "alpha", "tick", "{\"t\":1}"]));
        assert_eq!(b.output["delivered"].as_array().map(|v| v.len()), Some(2));
        run(&mut rt, &a(&["blacklist", "add", "gamma", "alpha"]));
        let blocked = run(&mut rt, &a(&["send", "alpha", "gamma", "{}"]));
        assert_eq!(blocked.output["outcome"], "blocked");
        let list = run(&mut rt, &a(&["blacklist", "list", "gamma"]));
        assert_eq!(list.output["blocked"][0], "alpha");
    }

    #[test]
    fn alias_and_own_registry_commands() {
        let mut rt = PluginRuntime::new();
        assert!(run(&mut rt, &a(&["alias", "alpha", "ui", "plugin.ui.main"])).ok);
        run(&mut rt, &a(&["send", "alpha", "@ui", "{\"go\":true}"]));
        assert_eq!(rt.bus.inbox_len("plugin.ui.main"), 1);
        run(&mut rt, &a(&["own", "set", "alpha", "state", "{\"v\":7}"]));
        run(&mut rt, &a(&["own", "publish", "alpha", "state"]));
        let read = run(&mut rt, &a(&["own", "read", "alpha", "state"]));
        assert_eq!(read.output["value"]["v"], 7);
        let keys = run(&mut rt, &a(&["own", "keys", "alpha"]));
        assert_eq!(keys.output["keys"][0], "state");
    }

    #[test]
    fn window_i18n_model_depends_ready_dump_unload() {
        let mut rt = PluginRuntime::new();
        let w = "{\"window\":\"host.main\",\"layer\":\"veil\",\"provider\":\"alpha\",\"z\":5,\"rect\":[0,0,100,50],\"opacity\":60,\"click_through\":true}";
        assert_eq!(run(&mut rt, &a(&["window", "add", w])).output["result"], "ok");
        assert_eq!(run(&mut rt, &a(&["window", "view", "host.main"])).output["top"], "veil");
        assert_eq!(run(&mut rt, &a(&["i18n", "set", "alpha", "en-US", "plugin.alpha.title", "Title"])).output["result"], "ok");
        assert_eq!(run(&mut rt, &a(&["i18n", "get", "en-US", "plugin.alpha.title"])).output["text"], "Title");
        let m = run(&mut rt, &a(&["model", "invoke", "model.translate", "{\"text\":\"hi\"}"]));
        assert_eq!(m.output["value"]["state"], "pending_model");
        assert!(m.output["value"]["translation"].is_null());
        assert_eq!(run(&mut rt, &a(&["model", "state", "model.rank"])).output["state"], "pending");
        run(&mut rt, &a(&["depends", "alpha", "plugin.alpha.tool"]));
        assert_eq!(run(&mut rt, &a(&["ready", "alpha"])).output["ready"], false);
        let d = run(&mut rt, &a(&["dump"]));
        assert!(d.output["dump"]["apis"].as_array().unwrap().len() >= 7);
        run(&mut rt, &a(&["unload", "alpha"]));
        assert_eq!(rt.windows.count("host.main"), 0);
    }
    #[test]
    fn manifest_abi_and_contract_cli_commands() {
        let mut rt = PluginRuntime::new();
        let good = r#"{"schemaVersion":"1","apiVersion":"1","id":"com.kcu.alpha","version":"1.0.0","name":"Alpha","dirBinding":"com.kcu.alpha","componentSha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","entry":"native","activationEvents":["onStartup"],"contributes":[{"kind":"commands","name":"plugin.alpha.run","summary":"Run"}],"capabilities":["host.uuid.v5"],"grants":[],"dependsOn":[],"limits":{},"config":{}}"#;
        let m = run(&mut rt, &a(&["manifest", "validate", good]));
        assert!(m.ok);
        assert_eq!(m.output["code"], "ok");
        assert_eq!(m.output["manifest"]["id"], "com.kcu.alpha");
        let bad = run(&mut rt, &a(&["manifest", "validate", r#"{"schemaVersion":"9"}"#]));
        assert!(!bad.ok);
        assert_eq!(bad.output["code"], "bad_schema_version");
        let abi = r#"{"struct_size":48,"abi_version":1,"plugin_id":"com.kcu.alpha","plugin_version":"1.0.0","init_symbol":"kcu_plugin_init","shutdown_symbol":"kcu_plugin_shutdown"}"#;
        let n = run(&mut rt, &a(&["abi", "negotiate", abi]));
        assert!(n.ok);
        assert_eq!(n.output["code"], "accepted_v1");
        let tr = run(&mut rt, &a(&["contract", "translate", r#"{"text":["hello"],"target_locale":"zh-CN"}"#]));
        assert_eq!(tr.output["value"]["state"], "pending_model");
        assert!(tr.output["value"]["translations"][0]["text"].is_null());
        let rk = run(&mut rt, &a(&["contract", "rank", r#"{"query":"q","documents":[{"id":"a","score":1},{"id":"b","score":9}],"top_n":2}"#]));
        assert_eq!(rk.output["value"]["results"][0]["index"], 1);
        assert_eq!(run(&mut rt, &a(&["manifest", "fields"])).output["contract"]["schemaVersion"], "1");
    }

    #[test]
    fn login_lock_cli_status_verify_fields_selftest() {
        let mut rt = PluginRuntime::new();
        let s = run(&mut rt, &a(&["login-lock", "status"]));
        assert!(s.ok);
        assert_eq!(s.output["locked"].as_bool(), Some(true));
        assert_eq!(s.output["owner_key_configured"].as_bool(), Some(false));
        assert_eq!(s.output["policy"], "replace_denied_without_owner_key");
        let v = run(&mut rt, &a(&["login-lock", "verify", &hex::encode(KCU_LOGIN_PAGE_V1)]));
        assert_eq!(v.output["code"], "allowed_builtin");
        let v2 = run(&mut rt, &a(&["login-lock", "verify", "6b6375"]));
        assert_eq!(v2.output["code"], "denied_unconfigured");
        assert_eq!(v2.output["ok"], false);
        let f = run(&mut rt, &a(&["login-lock", "fields"]));
        assert_eq!(f.output["rule"], "compile_time_anchor_no_env_override");
        let st = run(&mut rt, &a(&["login-lock", "selftest"]));
        assert_eq!(st.output["cases"]["builtin"], "allowed_builtin");
        assert_eq!(st.output["cases"]["replacement_without_key"], "denied_no_proof");
        assert_eq!(st.output["cases"]["wrong_key"], "denied_key_mismatch");
        assert_eq!(st.output["cases"]["owner_symmetric_key"], "allowed_with_key");
        assert_eq!(st.output["cases"]["owner_ed25519_key"], "allowed_with_key");
        assert_eq!(st.output["default_guard_replacement"], "denied_unconfigured");
    }

}
