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
    KcuLoginGuard, KcuLoginProof, KCU_LOGIN_PAGE_V1,
};
use crate::plugins::plugin_net_gate::{
    parse_net_request, KcuEgressPolicy, KcuNetGate, KcuNetIntent,
    KcuNetRequest, KcuNetResponse, KcuProcessRole, KcuUserDataScope,
    KcuGrantGate, KcuDeploymentProfile, KcuProcessModel, KcuEgressIsolation,
    KcuIpcKind, KcuLoginBridge, KCU_NET_MAX_REQUEST_BYTES,
    KCU_NET_MAX_RESPONSE_BYTES, KCU_NET_RATE_PER_WINDOW,
};
use crate::plugins::models::MODEL_SLOTS;
use crate::plugins::runtime::PluginRuntime;
use crate::plugins::util::CLI_SENDER;
use serde_json::{json, Value};

pub const CLI_COMMANDS: &[&str] = &[
    "help", "list-apis", "probe", "call", "call-host", "grant", "send",
    "broadcast", "subscribe", "poll", "blacklist", "alias", "own", "window",
    "i18n", "model", "depends", "ready", "unload", "dump",
    "manifest", "abi", "contract", "login-lock", "secure",
    "authz", "deploy", "login-bridge", "model-assets", "model-options", "model-install",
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
                    let ga = KcuLoginGuard::with_trusted([0u8; 32], trusted_pk);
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
        "net-gate" => {
            let Some(op) = arg(args, 1) else {
                return err("usage: net-gate <status|policy|check|login|fields|selftest|response>", cmd);
            };
            match op {
                "status" => ok(KcuNetGate::new().status()),
                "fields" => ok(KcuNetGate::contract_snapshot()),
                "policy" => {
                    let g = KcuNetGate::new();
                    ok(json!({
                        "ok": true,
                        "firewall_plan": g.firewall_plan().iter().map(|r| json!({
                            "role": r.role.code(), "action": r.action,
                            "ipv4": r.ipv4, "ipv6": r.ipv6, "note": r.note,
                        })).collect::<Vec<Value>>(),
                        "login_surface": g.login_surface_policy(),
                        "data_residency": g.data_residency(),
                    }))
                }
                "check" => {
                    let Some(raw) = arg(args, 2) else { return err("missing json", cmd) };
                    match parse_net_request(raw) {
                        Ok(r) => {
                            let d = KcuNetGate::new().submit(&r);
                            ok(json!({ "ok": d.allowed(), "code": d.code(), "plugin": r.plugin_id }))
                        }
                        Err(e) => CliResult {
                            ok: false,
                            output: json!({ "ok": false, "code": e.code.code(), "field": e.field }),
                        },
                    }
                }
                "login" => {
                    let intent = arg(args, 2).unwrap_or("render_login");
                    let raw = json!({
                        "plugin_id": "com.kcu.alpha", "request_id": "req-login",
                        "origin_role": "plugin_host", "method": "GET",
                        "target": "https:login.example.test", "body_bytes": 0,
                        "scope": "none", "intent": intent,
                        "declared_capability": "net.read", "user_consent": false,
                    }).to_string();
                    match parse_net_request(&raw) {
                        Ok(r) => {
                            let d = KcuNetGate::new().submit(&r);
                            ok(json!({ "ok": d.allowed(), "code": d.code(), "intent": intent }))
                        }
                        Err(e) => CliResult {
                            ok: false,
                            output: json!({ "ok": false, "code": e.code.code(), "field": e.field }),
                        },
                    }
                }
                "response" => {
                    let Some(raw) = arg(args, 2) else { return err("missing json", cmd) };
                    let Ok(v) = parse(raw) else { return err("bad_json", cmd) };
                    let g = KcuNetGate::new();
                    let rid = v.get("request_id").and_then(Value::as_str).unwrap_or("");
                    let resp = KcuNetResponse {
                        origin: v.get("origin").and_then(Value::as_str).unwrap_or("").to_string(),
                        request_id: rid.to_string(),
                        status_class: v.get("status_class").and_then(Value::as_str).unwrap_or("").to_string(),
                        body_bytes: v.get("body_bytes").and_then(Value::as_u64).unwrap_or(0) as u32,
                        stripped: v.get("stripped").and_then(Value::as_bool).unwrap_or(false),
                        from_gateway: v.get("from_gateway").and_then(Value::as_bool).unwrap_or(false),
                    };
                    ok(json!({ "ok": g.verify_response_origin(&resp, rid), "code": "response_origin_check" }))
                }
                "selftest" => {
                    let e = KcuEgressPolicy {
                        deny_all: false, https_only: true,
                        host_allowlist: vec!["https:api.example.test/v1".to_string()],
                        max_request_bytes: KCU_NET_MAX_REQUEST_BYTES,
                        max_response_bytes: KCU_NET_MAX_RESPONSE_BYTES,
                        timeout_ms: 30_000, rate_per_window: KCU_NET_RATE_PER_WINDOW,
                        owner_approved: true, user_approved: true,
                    };
                    let mut g = KcuNetGate::with_policy(e, vec!["net.read".to_string()]);
                    let ok_req = json!({
                        "plugin_id": "com.kcu.alpha", "request_id": "req-001",
                        "origin_role": "plugin_host", "method": "GET",
                        "target": "https:api.example.test/v1", "body_bytes": 0,
                        "scope": "none", "intent": "network",
                        "declared_capability": "net.read", "user_consent": false,
                    }).to_string();
                    let r = parse_net_request(&ok_req).unwrap_or_else(|_| KcuNetRequest {
                        plugin_id: "com.kcu.alpha".to_string(), request_id: "req-001".to_string(),
                        origin_role: KcuProcessRole::PluginHost, method: "GET".to_string(),
                        target: "https:api.example.test/v1".to_string(), body_bytes: 0,
                        scope: KcuUserDataScope::None, intent: KcuNetIntent::Network,
                        declared_capability: "net.read".to_string(), user_consent: false,
                    });
                    let forwarded = g.submit(&r);
                    let resp = g.build_response(forwarded, "req-001", "2xx", 64);
                    let resp_ok = resp.as_ref().map(|x| g.verify_response_origin(x, "req-001")).unwrap_or(false);
                    let mut phish = r.clone();
                    phish.intent = KcuNetIntent::RenderLogin;
                    let phishing = g.submit(&phish);
                    let mut cred = r.clone();
                    cred.scope = KcuUserDataScope::Credential;
                    cred.user_consent = true;
                    let credential = g.submit(&cred);
                    let mut forged = r.clone();
                    forged.origin_role = KcuProcessRole::LauncherCore;
                    let forged_d = g.submit(&forged);
                    let default_d = KcuNetGate::new().submit(&r);
                    let mut scope_req = r.clone();
                    scope_req.scope = KcuUserDataScope::PublicProfile;
                    let no_consent = g.submit(&scope_req);
                    ok(json!({
                        "ok": true,
                        "isolated_instance": true,
                        "production_gate_untouched": true,
                        "cases": {
                            "default_deny_all": default_d.code(),
                            "forwarded_via_launcher": forwarded.code(),
                            "launcher_owned_response": resp_ok,
                            "plugin_render_login": phishing.code(),
                            "credential_scope": credential.code(),
                            "forged_origin": forged_d.code(),
                            "missing_user_consent": no_consent.code(),
                        },
                    }))
                }
                _ => err("unknown_net_gate_op", cmd),
            }
        }
        "authz" => {
            let Some(op) = arg(args, 1) else {
                return err("usage: authz <status|check|prompt|policy>", cmd);
            };
            match op {
                "status" | "policy" => ok(KcuGrantGate::new().policy()),
                "check" => {
                    let Some(cap) = arg(args, 2) else { return err("missing capability", cmd) };
                    let scope = match arg(args, 3).unwrap_or("none") {
                        "public_profile" => KcuUserDataScope::PublicProfile,
                        "settings_meta" => KcuUserDataScope::SettingsMeta,
                        "selected_file" => KcuUserDataScope::SelectedFile,
                        "credential" => KcuUserDataScope::Credential,
                        _ => KcuUserDataScope::None,
                    };
                    let mut a = KcuGrantGate::new();
                    let d = a.authorize(cap, scope);
                    ok(json!({ "ok": d.allowed(), "code": d.code(), "cap": cap,
                               "high_risk": KcuGrantGate::is_high_risk(cap),
                               "forbidden": KcuGrantGate::is_forbidden(cap, scope) }))
                }
                "prompt" => {
                    let Some(cap) = arg(args, 2) else { return err("missing capability", cmd) };
                    let confirmed = arg(args, 3) == Some("true");
                    let mut a = KcuGrantGate::new();
                    let d = a.confirm_hard_prompt(cap, confirmed);
                    ok(json!({ "ok": d.allowed(), "code": d.code(), "cap": cap,
                               "user_confirmed": confirmed,
                               "note": "host_owns_the_non_skippable_prompt" }))
                }
                _ => err("unknown_authz_op", cmd),
            }
        }
        "deploy" => {
            let Some(op) = arg(args, 1) else {
                return err("usage: deploy <options|status|set>", cmd);
            };
            match op {
                "options" => ok(KcuDeploymentProfile::options()),
                "status" => ok(KcuDeploymentProfile::new().status()),
                "set" => {
                    let Some(pm) = arg(args, 2).and_then(KcuProcessModel::parse) else {
                        return err("bad process_model", cmd);
                    };
                    let ipc = match arg(args, 3).unwrap_or("windows_named_pipe") {
                        "unix_domain_socket" => KcuIpcKind::UnixDomainSocket,
                        "stdio_framed" => KcuIpcKind::StdioFramed,
                        _ => KcuIpcKind::WindowsNamedPipe,
                    };
                    let Some(ei) = arg(args, 4).and_then(KcuEgressIsolation::parse) else {
                        return err("bad egress_isolation", cmd);
                    };
                    ok(KcuDeploymentProfile::with(pm, ipc, ei).status())
                }
                _ => err("unknown_deploy_op", cmd),
            }
        }
        "login-bridge" => {
            let Some(op) = arg(args, 1) else {
                return err("usage: login-bridge <status|policy|begin|complete>", cmd);
            };
            let b = KcuLoginBridge::new();
            match op {
                "status" => ok(b.status()),
                "policy" => ok(b.policy()),
                "begin" => {
                    let Some(seed_hex) = arg(args, 2) else { return err("missing seed_hex", cmd) };
                    let Ok(bytes) = hex::decode(seed_hex) else { return err("bad_seed_hex", cmd) };
                    if bytes.len() != 32 { return err("seed_must_be_32_bytes", cmd) }
                    let mut seed = [0u8; 32];
                    seed.copy_from_slice(&bytes);
                    let pair = b.begin(&seed);
                    ok(json!({ "ok": true, "method": pair.method,
                               "verifier_len": pair.verifier.len(),
                               "challenge": pair.challenge, "state": pair.state,
                               "note": "verifier_never_in_authorize_url" }))
                }
                "complete" => {
                    let Some(raw) = arg(args, 2) else { return err("missing json", cmd) };
                    let Ok(v) = parse(raw) else { return err("bad_json", cmd) };
                    let seed_hex = v.get("seed").and_then(Value::as_str).unwrap_or("");
                    let Ok(bytes) = hex::decode(seed_hex) else { return err("bad_seed", cmd) };
                    if bytes.len() != 32 { return err("seed_must_be_32_bytes", cmd) }
                    let mut seed = [0u8; 32];
                    seed.copy_from_slice(&bytes);
                    let pair = b.begin(&seed);
                    let code = v.get("code").and_then(Value::as_str).unwrap_or("");
                    let state = v.get("state").and_then(Value::as_str).unwrap_or("");
                    let c = b.complete(&pair, code, state);
                    ok(json!({ "ok": c.state_valid && c.code_present,
                               "state_valid": c.state_valid,
                               "code_present": c.code_present,
                               "pkce_bound": c.pkce_bound, "next": c.next }))
                }
                _ => err("unknown_login_bridge_op", cmd),
            }
        }
        "model-assets" => {
            let Some(op) = arg(args, 1) else {
                return err("usage: model-assets <list|status|slot|bind|contract|options|install>", cmd);
            };
            use crate::plugins::model_assets::{ModelAssetRegistry, MODEL_ASSETS};
            match op {
                "list" => ok(json!({ "ok": true,
                    "assets": MODEL_ASSETS.iter().map(|a| json!({
                        "id": a.id, "slot": a.slot, "path": a.path,
                        "kind": a.kind.code(), "mode": a.mode.code(),
                        "license_ref": a.license_ref, "files": a.files.len(),
                    })).collect::<Vec<Value>>() })),
                "status" | "contract" => {
                    let r = ModelAssetRegistry::new();
                    ok(if op == "status" { r.status() } else { r.contract() })
                }
                "slot" => {
                    let Some(slot) = arg(args, 2) else { return err("missing slot", cmd) };
                    ok(json!({ "ok": true, "slot": slot,
                        "assets": ModelAssetRegistry::for_slot(slot).iter()
                            .map(|a| a.id).collect::<Vec<&str>>() }))
                }
                "bind" => {
                    let (Some(slot), Some(id)) = (arg(args, 2), arg(args, 3)) else {
                        return err("usage: model-assets bind <slot> <asset-id>", cmd);
                    };
                    let mut r = ModelAssetRegistry::new();
                    let d = r.bind(slot, id);
                    ok(json!({ "ok": d == crate::plugins::model_assets::AssetBindResult::Ok,
                               "code": d.code(), "slot": slot, "asset": id,
                               "note": "declaration_only_runtime_unstarted" }))
                }
                "options" => {
                    let Some(slot) = arg(args, 2) else { return err("missing slot", cmd) };
                    ok(ModelAssetRegistry::new().options(slot))
                }
                "install" => {
                    let Some(id) = arg(args, 2) else { return err("missing asset-id", cmd) };
                    let mut r = ModelAssetRegistry::new();
                    let done = r.install(id);
                    ok(json!({ "ok": done, "asset": id,
                               "state": if done { "installed" } else { "refused" },
                               "note": "declaration_only_no_file_copied" }))
                }
                _ => err("unknown_model_assets_op", cmd),
            }
        }
        "model-options" => {
            let Some(slot) = arg(args, 1) else { return err("usage: model-options <slot>", cmd) };
            ok(crate::plugins::model_assets::ModelAssetRegistry::new().options(slot))
        }
        "model-install" => {
            let Some(id) = arg(args, 1) else { return err("usage: model-install <asset-id>", cmd) };
            let mut r = crate::plugins::model_assets::ModelAssetRegistry::new();
            let done = r.install(id);
            ok(json!({ "ok": done, "asset": id,
                       "state": if done { "installed" } else { "refused" },
                       "note": "declaration_only_no_file_copied" }))
        }
        _ => err("unknown_command", cmd),
    }
}


/// 105 entry point. The binary keeps one SecureRuntime alive for the whole
/// process so `approve-all` really unlocks later `delete` calls in one run.
pub fn run_secure(sec: &mut crate::plugins::inner_route::SecureRuntime, args: &[String]) -> CliResult {
    use crate::plugins::api_catalog::{
        by_domain, by_tier, count, domains, summary, validate_apis, ApiTier, Transport,
    };
    use crate::plugins::inner_route::{SecureActor, SecureError, SecureRuntime};

    let actor = |s: &str| SecureActor::parse(s);
    let tr = |s: Option<&str>| -> Option<Transport> {
        match s { None => Some(Transport::InProcess), Some(x) => Transport::parse(x) }
    };
    let err_code = |e: SecureError| CliResult {
        ok: false,
        output: json!({ "ok": false, "code": e.code() }),
    };
    let Some(cmd) = arg(args, 1) else {
        return err("usage: secure <status|catalog|...>", "secure");
    };
    match cmd {
        "status" => ok(json!({ "ok": true, "status": sec.status() })),
        "fields" => ok(json!({ "ok": true, "contract": SecureRuntime::contract_snapshot() })),
        "catalog" => ok(json!({
            "ok": true, "count": count(), "min_required": MIN_API_COUNT_LOCAL,
            "domains": domains(), "summary": summary(), "valid": validate_apis() == Ok(()),
        })),
        "catalog-domain" => {
            let Some(d) = arg(args, 2) else { return err("missing domain", cmd) };
            let rows: Vec<Value> = by_domain(d).iter().map(|s| json!({
                "id": s.id, "tier": s.tier.code(), "flags": s.flags.iter().collect::<Vec<&String>>(),
            })).collect();
            ok(json!({ "ok": true, "domain": d, "count": rows.len(), "apis": rows }))
        }
        "catalog-tier" => {
            let Some(x) = arg(args, 2) else { return err("missing tier", cmd) };
            let Some(tier) = ApiTier::parse(x) else { return err("bad tier", cmd) };
            let rows: Vec<String> = by_tier(tier).iter().map(|s| s.id.clone()).collect();
            ok(json!({ "ok": true, "tier": x, "count": rows.len(), "apis": rows }))
        }
        "route" => {
            let (Some(a), Some(api)) = (arg(args, 2), arg(args, 3)) else {
                return err("usage: secure route <actor> <api> [target] [transport]", cmd);
            };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            let target = arg(args, 4).unwrap_or("target");
            let Some(t) = tr(arg(args, 5)) else { return err("bad transport", cmd) };
            let d = sec.check(&ac, api, target, None, None, t);
            ok(json!({ "ok": d.allowed(), "code": d.code(), "actor": a, "api": api,
                       "transport": t.code(), "inner": sec.is_certified(ac.id()) }))
        }
        "certify" => {
            let (Some(a), Some(pl)) = (arg(args, 2), arg(args, 3)) else {
                return err("usage: secure certify <owner|plugin:id> <plugin>", cmd);
            };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.certify(&ac, pl) {
                Ok(()) => ok(json!({ "ok": true, "code": "certified", "plugin": pl })),
                Err(e) => err_code(e),
            }
        }
        "revoke-cert" => {
            let (Some(a), Some(pl)) = (arg(args, 2), arg(args, 3)) else {
                return err("usage: secure revoke-cert <actor> <plugin>", cmd);
            };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.revoke_cert(&ac, pl) {
                Ok(()) => ok(json!({ "ok": true, "code": "revoked", "plugin": pl })),
                Err(e) => err_code(e),
            }
        }
        "approve-all" => {
            let Some(a) = arg(args, 2) else { return err("missing actor", cmd) };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.approve_all(&ac) {
                Ok(()) => ok(json!({ "ok": true, "code": "granted", "scope": "all_confirmations" })),
                Err(e) => err_code(e),
            }
        }
        "revoke-all" => {
            let Some(a) = arg(args, 2) else { return err("missing actor", cmd) };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.revoke_all(&ac) {
                Ok(()) => ok(json!({ "ok": true, "code": "revoked", "scope": "all_confirmations" })),
                Err(e) => err_code(e),
            }
        }
        "confirm" => {
            let (Some(a), Some(api)) = (arg(args, 2), arg(args, 3)) else {
                return err("usage: secure confirm <actor> <api> [target]", cmd);
            };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.confirm_one(&ac, api, arg(args, 4).unwrap_or("target")) {
                Ok(()) => ok(json!({ "ok": true, "code": "confirmed", "api": api })),
                Err(e) => err_code(e),
            }
        }
        "delete" => {
            let (Some(a), Some(target)) = (arg(args, 2), arg(args, 3)) else {
                return err("usage: secure delete <actor> <target>", cmd);
            };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            ok(sec.delete(&ac, target))
        }
        "credential" => {
            let (Some(a), Some(scope), Some(op)) = (arg(args, 2), arg(args, 3), arg(args, 4)) else {
                return err("usage: secure credential <actor> <scope> <op> [transport]", cmd);
            };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            let Some(t) = tr(arg(args, 5)) else { return err("bad transport", cmd) };
            match sec.credential_use(&ac, scope, op, t) {
                Ok(v) => ok(v),
                Err(e) => err_code(e),
            }
        }
        "audit" => {
            let Some(a) = arg(args, 2) else { return err("missing actor", cmd) };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.audit_view(&ac) {
                Ok(lines) => ok(json!({ "ok": true, "count": lines.len(), "lines": lines })),
                Err(e) => err_code(e),
            }
        }
        "watch" => {
            let Some(a) = arg(args, 2) else { return err("missing actor", cmd) };
            let Some(ac) = actor(a) else { return err("bad actor", cmd) };
            match sec.watch(&ac) {
                Ok(n) => ok(json!({ "ok": true, "watching": true, "lines": n })),
                Err(e) => err_code(e),
            }
        }
        "selftest" => ok(secure_selftest()),
        _ => err("unknown_secure_op", cmd),
    }
}

const MIN_API_COUNT_LOCAL: usize = 200;

fn secure_selftest() -> Value {
    use crate::plugins::inner_route::SecureRuntime;
    use crate::plugins::api_catalog::Transport;
    let mut s = SecureRuntime::new();
    let owner = crate::plugins::inner_route::SecureActor::Owner;
    let p1 = crate::plugins::inner_route::SecureActor::Plugin("p1".to_string());
    let blocked_delete = s.delete(&owner, "cli.cmd.a")["code"].as_str().unwrap_or("").to_string();
    let self_blocked = s.check(&p1, "plugin.unload", "p1", None, None, Transport::InProcess).code().to_string();
    let inner_blocked = s.check(&p1, "route.table.read", "r", None, None, Transport::InProcess).code().to_string();
    let token_blocked = s.check(&owner, "auth.read_token_file", "c", None, None, Transport::InProcess).code().to_string();
    let remote_blocked = s.credential_use(&p1, "cf", "sign", Transport::Remote).err().map(|e| e.code().to_string());
    let plugin_confirm_blocked = s.approve_all(&p1).err().map(|e| e.code().to_string());
    s.certify(&owner, "p1").unwrap_or_default();
    let inner_open = s.check(&p1, "route.table.read", "r", None, None, Transport::InProcess).code().to_string();
    s.approve_all(&owner).unwrap_or_default();
    let delete_ok = s.delete(&owner, "cli.cmd.a")["deleted"].as_bool().unwrap_or(false);
    let delete_ok2 = s.delete(&owner, "cli.cmd.b")["deleted"].as_bool().unwrap_or(false);
    let cred = s.credential_use(&p1, "cf", "sign", Transport::InProcess).unwrap_or(json!({}));
    json!({
        "ok": true,
        "catalog_apis": crate::plugins::api_count(),
        "catalog_domains": crate::plugins::api_domains().len(),
        "steps": {
            "delete_without_confirm": blocked_delete,
            "plugin_confirm_blocked": plugin_confirm_blocked,
            "self_management": self_blocked,
            "uncertified_inner": inner_blocked,
            "token_direct_read": token_blocked,
            "remote_transport": remote_blocked,
        },
        "after_owner_actions": {
            "certified_inner": inner_open,
            "approve_all_delete_1": delete_ok,
            "approve_all_delete_2": delete_ok2,
            "credential_token": cred.get("token").cloned().unwrap_or(Value::Null),
            "credential_transport": cred.get("transport").cloned().unwrap_or(Value::Null),
        },
        "audit_lines": s.audit_summary()["lines"].as_u64().unwrap_or(0),
        "production_runtime_isolated": true,
    })
}

pub fn secure_selftest_public() -> Value { secure_selftest() }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::plugin_net_gate::{
        KCU_HIGH_RISK_CAPABILITIES, KCU_FORBIDDEN_CAPABILITY_PREFIXES,
    };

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

    #[test]
    fn secure_catalog_and_selftest_are_exposed() {
        let v = secure_selftest_public();
        assert!(v["catalog_apis"].as_u64().unwrap_or(0) >= 200);
        assert_eq!(v["catalog_domains"].as_u64(), Some(28));
        assert_eq!(v["steps"]["delete_without_confirm"], "needs_confirmation");
        assert_eq!(v["steps"]["plugin_confirm_blocked"], "plugin_cannot_confirm");
        assert_eq!(v["steps"]["self_management"], "denied_self_management");
        assert_eq!(v["steps"]["uncertified_inner"], "denied_uncertified");
        assert_eq!(v["steps"]["token_direct_read"], "denied_core_protected_direct_read");
        assert_eq!(v["after_owner_actions"]["certified_inner"], "allowed");
        assert_eq!(v["after_owner_actions"]["approve_all_delete_1"], true);
        assert_eq!(v["after_owner_actions"]["approve_all_delete_2"], true);
        assert!(v["after_owner_actions"]["credential_token"].is_null());
        assert_eq!(v["after_owner_actions"]["credential_transport"], "in_process");
    }

    #[test]
    fn run_secure_status_catalog_route_audit() {
        let mut sec = crate::plugins::inner_route::SecureRuntime::new();
        let st = run_secure(&mut sec, &a(&["secure", "status"]));
        assert_eq!(st.output["status"]["catalog"]["apis"].as_u64().unwrap_or(0) >= 200, true);
        let c = run_secure(&mut sec, &a(&["secure", "catalog"]));
        assert_eq!(c.output["valid"], true);
        assert_eq!(c.output["min_required"], 200);
        let d = run_secure(&mut sec, &a(&["secure", "catalog-domain", "download"]));
        assert_eq!(d.output["count"], 12);
        let t = run_secure(&mut sec, &a(&["secure", "catalog-tier", "core"]));
        assert_eq!(t.output["count"], 8);
        let r = run_secure(&mut sec, &a(&["secure", "route", "owner", "download.progress.read"]));
        assert_eq!(r.output["code"], "allowed");
        let bad = run_secure(&mut sec, &a(&["secure", "route", "plugin:p1", "route.table.read"]));
        assert_eq!(bad.output["code"], "denied_uncertified");
        let del = run_secure(&mut sec, &a(&["secure", "delete", "owner", "cli.cmd.x"]));
        assert_eq!(del.output["code"], "needs_confirmation");
        let ap = run_secure(&mut sec, &a(&["secure", "approve-all", "owner"]));
        assert_eq!(ap.output["code"], "granted");
        let del2 = run_secure(&mut sec, &a(&["secure", "delete", "owner", "cli.cmd.x"]));
        assert_eq!(del2.output["deleted"], true);
        let cred = run_secure(&mut sec, &a(&["secure", "credential", "plugin:p1", "cf", "sign"]));
        assert!(cred.output["token"].is_null());
        assert_eq!(cred.output["transport"], "in_process");
        let remote = run_secure(&mut sec, &a(&["secure", "credential", "plugin:p1", "cf", "sign", "remote"]));
        assert_eq!(remote.output["code"], "denied_remote_transport");
        let au = run_secure(&mut sec, &a(&["secure", "audit", "owner"]));
        assert!(au.output["count"].as_u64().unwrap_or(0) > 0);
        let sel = run_secure(&mut sec, &a(&["secure", "selftest"]));
        assert_eq!(sel.output["ok"], true);
    }

    #[test]
    fn net_gate_cli_status_policy_check_login_fields_selftest_response() {
        let mut rt = PluginRuntime::new();
        let s = run(&mut rt, &a(&["net-gate", "status"]));
        assert_eq!(s.output["topology"], "plugin_host_process_egress_denied");
        assert_eq!(s.output["egress_deny_all"].as_bool(), Some(true));
        assert_eq!(s.output["process_started"].as_bool(), Some(false));
        let p = run(&mut rt, &a(&["net-gate", "policy"]));
        assert_eq!(p.output["firewall_plan"].as_array().map(|v| v.len()), Some(3usize));
        assert_eq!(p.output["login_surface"]["embedded_web_view"], "denied");
        assert_eq!(p.output["data_residency"]["holder"], "user_launcher");
        let good = r#"{"plugin_id":"com.kcu.alpha","request_id":"req-001","origin_role":"plugin_host","method":"GET","target":"https:api.example.test/v1","body_bytes":0,"scope":"none","intent":"network","declared_capability":"net.read","user_consent":false}"#;
        let c = run(&mut rt, &a(&["net-gate", "check", good]));
        assert_eq!(c.output["code"], "denied_egress_blocked");
        assert_eq!(c.output["ok"], false);
        let l = run(&mut rt, &a(&["net-gate", "login", "replace_login_page"]));
        assert_eq!(l.output["code"], "denied_phishing_surface");
        let f = run(&mut rt, &a(&["net-gate", "fields"]));
        assert_eq!(f.output["rule"], "plugin_no_direct_socket_launcher_forwards_and_returns");
        let st = run(&mut rt, &a(&["net-gate", "selftest"]));
        assert_eq!(st.output["cases"]["default_deny_all"], "denied_egress_blocked");
        assert_eq!(st.output["cases"]["forwarded_via_launcher"], "forwarded");
        assert_eq!(st.output["cases"]["launcher_owned_response"].as_bool(), Some(true));
        assert_eq!(st.output["cases"]["plugin_render_login"], "denied_phishing_surface");
        assert_eq!(st.output["cases"]["credential_scope"], "denied_credential_scope");
        assert_eq!(st.output["cases"]["forged_origin"], "denied_forged_origin");
        // 106: ordinary scopes are granted by default; the old per-item
        // consent rejection no longer fires. A high-risk capability must
        // instead raise a non-skippable hard prompt.
        assert_eq!(st.output["cases"]["missing_user_consent"], "forwarded");
        let fake = r#"{"origin":"plugin_host","request_id":"req-001","status_class":"2xx","body_bytes":64,"stripped":true,"from_gateway":true}"#;
        let rsp = run(&mut rt, &a(&["net-gate", "response", fake]));
        assert_eq!(rsp.output["ok"], false);
    }

    #[test]
    fn cli_106_authz_deploy_login_bridge_owner_decisions() {
        let mut rt = PluginRuntime::new();
        let auth = run(&mut rt, &a(&["authz", "check", "host.uuid.v5"]));
        assert_eq!(auth.output["code"], "granted_normal");
        assert_eq!(auth.output["ok"], true);
        assert_eq!(auth.output["high_risk"], false);
        let hr = run(&mut rt, &a(&["authz", "check", "file.delete"]));
        assert_eq!(hr.output["code"], "hard_prompt_required");
        assert_eq!(hr.output["high_risk"], true);
        let fb = run(&mut rt, &a(&["authz", "check", "credential.read"]));
        assert_eq!(fb.output["code"], "denied_forbidden");
        assert_eq!(fb.output["forbidden"], true);
        let no = run(&mut rt, &a(&["authz", "check", "net.read", "credential"]));
        assert_eq!(no.output["code"], "denied_forbidden");
        let p0 = run(&mut rt, &a(&["authz", "prompt", "file.delete", "false"]));
        assert_eq!(p0.output["code"], "hard_prompt_required");
        let p1 = run(&mut rt, &a(&["authz", "prompt", "file.delete", "true"]));
        assert_eq!(p1.output["code"], "granted_after_hard_prompt");
        let p2 = run(&mut rt, &a(&["authz", "prompt", "credential.read", "true"]));
        assert_eq!(p2.output["code"], "denied_forbidden");
        let pol = run(&mut rt, &a(&["authz", "policy"]));
        assert_eq!(pol.output["normal_default"], "all_granted");
        assert_eq!(pol.output["high_risk"], "hard_prompt_required_non_skippable");
        assert_eq!(pol.output["high_risk_list"].as_array().map(|v| v.len()), Some(KCU_HIGH_RISK_CAPABILITIES.len()));
        assert_eq!(pol.output["forbidden_prefixes"].as_array().map(|v| v.len()), Some(KCU_FORBIDDEN_CAPABILITY_PREFIXES.len()));

        let o = run(&mut rt, &a(&["deploy", "options"]));
        assert_eq!(o.output["all_selectable"], true);
        assert_eq!(o.output["hard_pinned"], false);
        assert_eq!(o.output["process_model"].as_array().map(|v| v.len()), Some(3usize));
        let d = run(&mut rt, &a(&["deploy", "set", "wasm_component", "unix_domain_socket", "wfp_per_process"]));
        assert_eq!(d.output["process_model"], "wasm_component");
        assert_eq!(d.output["ipc"], "unix_domain_socket");
        assert_eq!(d.output["egress_isolation"], "wfp_per_process");
        let bad = run(&mut rt, &a(&["deploy", "set", "nope", "stdio_framed", "no_socket_capability"]));
        assert_eq!(bad.output["ok"], false);

        let st = run(&mut rt, &a(&["login-bridge", "status"]));
        assert_eq!(st.output["connected"], true);
        let pol2 = run(&mut rt, &a(&["login-bridge", "policy"]));
        assert_eq!(pol2.output["mode"], "system_browser_pkce_loopback");
        assert_eq!(pol2.output["login_page_replace"], "104_owner_key_only");
        assert_eq!(pol2.output["embedded_web_view"], "denied");
        assert_eq!(pol2.output["plugin_can_own_any_of_these"], false);
        assert_eq!(pol2.output["loopback_port"], "host_supplied_dynamic_not_hardpinned");
        assert_eq!(pol2.output["host_hooks"]["launch_system_browser"], "unstarted");
        let seed = "0707070707070707070707070707070707070707070707070707070707070707";
        let bg = run(&mut rt, &a(&["login-bridge", "begin", seed]));
        assert_eq!(bg.output["method"], "S256");
        assert_eq!(bg.output["verifier_len"], 64);
        let state = bg.output["state"].as_str().unwrap_or("").to_string();
        assert_eq!(state.len(), 32);
        let good = json!({ "seed": seed, "code": "auth-code", "state": state }).to_string();
        let c = run(&mut rt, &a(&["login-bridge", "complete", &good]));
        assert_eq!(c.output["ok"], true);
        assert_eq!(c.output["next"], "launcher_token_exchange");
        let evil = json!({ "seed": seed, "code": "auth-code", "state": "forged-state" }).to_string();
        let c2 = run(&mut rt, &a(&["login-bridge", "complete", &evil]));
        assert_eq!(c2.output["ok"], false);
        assert_eq!(c2.output["state_valid"], false);
    }

    #[test]
    fn cli_108_model_assets_license_separation_and_declaration_only() {
        let mut rt = PluginRuntime::new();
        let l = run(&mut rt, &a(&["model-assets", "list"]));
        let arr = l.output["assets"].as_array().unwrap();
        assert_eq!(arr.len(), 3);
        for x in arr {
            assert!(x["license_ref"].as_str().unwrap().starts_with("LICENSE-MODELS.md#"));
            assert!(x["path"].as_str().unwrap().starts_with("zip/"));
        }
        let s = run(&mut rt, &a(&["model-assets", "status"]));
        assert_eq!(s.output["license_file"], "LICENSE-MODELS.md");
        assert_eq!(s.output["state"], "assets_declared");
        assert_eq!(s.output["runtime"], "runtime_unstarted");
        assert_eq!(s.output["inference_started"], false);
        assert_eq!(s.output["code_license"], "GPL-3.0-only");
        assert_eq!(s.output["aggregation"], "independent_works_each_keeps_its_own_license");
        let tr = run(&mut rt, &a(&["model-assets", "slot", "model.translate"]));
        assert_eq!(tr.output["assets"].as_array().map(|v| v.len()), Some(2usize));
        let rk = run(&mut rt, &a(&["model-assets", "slot", "model.rank"]));
        assert_eq!(rk.output["assets"][0], "modmatch");
        let c = run(&mut rt, &a(&["model-assets", "contract"]));
        assert_eq!(c.output["zero_new_crates"], true);
        assert_eq!(c.output["host_hooks"]["load_onnx_sessions"], "runtime_unstarted");
        // 109: modmatch is an optional search option; missing = greyed out.
        let ok = run(&mut rt, &a(&["model-assets", "bind", "model.rank", "modmatch"]));
        assert_eq!(ok.output["code"], "not_installed");
        assert_eq!(ok.output["note"], "declaration_only_runtime_unstarted");
        let mm = run(&mut rt, &a(&["model-assets", "bind", "model.rank", "mc_mt_en_zh_v1"]));
        assert_eq!(mm.output["code"], "slot_mismatch");
        let bad = run(&mut rt, &a(&["model-assets", "bind", "model.nope", "modmatch"]));
        assert_eq!(bad.output["code"], "unknown_slot");
        // 102 fallback stays untouched by asset declarations.
        let m = run(&mut rt, &a(&["model", "state", "model.rank"]));
        assert_eq!(m.output["state"], "pending");
    }

    #[test]
    fn cli_109_shipping_modes_greyed_option_and_manual_install() {
        let mut rt = PluginRuntime::new();
        let st = run(&mut rt, &a(&["model-assets", "status"]));
        assert_eq!(st.output["built_in"], "mc_mt_en_zh_v1");
        assert_eq!(st.output["reserved_port_not_built_in"], "mc-en-zh-onnx-int8-v5");
        assert_eq!(st.output["optional_install"], "modmatch");
        assert_eq!(st.output["eos"], "embed_keep_epic_terms_no_open_source_license");
        assert_eq!(st.output["glm"], "design_draft_not_real_model_name_glm");
        assert_eq!(st.output["packages_declared"], 6);
        let l = run(&mut rt, &a(&["model-assets", "list"]));
        let arr = l.output["assets"].as_array().unwrap();
        let modes: std::collections::BTreeMap<String, String> = arr.iter()
            .map(|x| (x["id"].as_str().unwrap().to_string(), x["mode"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(modes.get("mc_mt_en_zh_v1").map(String::as_str), Some("built_in"));
        assert_eq!(modes.get("mc-en-zh-onnx-int8-v5").map(String::as_str), Some("reserved_port"));
        assert_eq!(modes.get("modmatch").map(String::as_str), Some("optional_install"));
        let o = run(&mut rt, &a(&["model-options", "model.rank"]));
        assert_eq!(o.output["always_show"], true);
        assert_eq!(o.output["default_greyed_when_missing"], true);
        assert_eq!(o.output["options"][0]["visible"], true);
        assert_eq!(o.output["options"][0]["selectable"], false);
        assert_eq!(o.output["options"][0]["install_manually"], true);
        let ins = run(&mut rt, &a(&["model-install", "modmatch"]));
        assert_eq!(ins.output["state"], "installed");
        assert_eq!(ins.output["note"], "declaration_only_no_file_copied");
        let no = run(&mut rt, &a(&["model-install", "mc_mt_en_zh_v1"]));
        assert_eq!(no.output["state"], "refused");
        let rp = run(&mut rt, &a(&["model-assets", "bind", "model.translate", "mc-en-zh-onnx-int8-v5"]));
        assert_eq!(rp.output["code"], "reserved_port_only");
        let bi = run(&mut rt, &a(&["model-assets", "bind", "model.translate", "mc_mt_en_zh_v1"]));
        assert_eq!(bi.output["code"], "ok");
        let snap = run(&mut rt, &a(&["model-assets", "contract"]));
        assert_eq!(snap.output["model.translate"]["built_in"], "mc_mt_en_zh_v1");
        assert_eq!(snap.output["model.translate"]["reserved_port_only"], "mc-en-zh-onnx-int8-v5");
        assert_eq!(snap.output["model.rank"]["option"], "aggregated_search_shown_greyed_until_manual_install");
    }

}
