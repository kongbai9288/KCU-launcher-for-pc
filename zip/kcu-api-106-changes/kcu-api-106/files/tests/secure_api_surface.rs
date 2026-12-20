//! 106: developer-facing example for the completed API surface.
//!
//! Run with `cargo test --test secure_api_surface`. Covers contract docs,
//! the unified invoke pipeline, the pending-confirmation round trip and the
//! built-in handler registry through the crate's public exports only.
use kcu_core::plugins::{
    api_describe, api_doc, api_doc_count, api_docs, validate_docs, ApiCall, HandlerRegistry,
    InvokeError, SecureActor, SecureRuntime, Transport, RESPONSE_FIELDS,
};
use serde_json::json;

#[test]
fn every_catalogue_api_has_a_contract_doc() {
    assert_eq!(validate_docs(), Ok(()));
    assert_eq!(api_doc_count(), api_docs().len());
    let d = api_describe("firstrun.state.read").expect("new domain API is described");
    assert_eq!(d["domain"], "firstrun");
    assert_eq!(d["tier"], "outer");
    assert_eq!(d["stability"], "stable");
    assert!(d["summary"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
    let inner = api_doc("route.table.read").expect("inner API doc");
    assert_eq!(inner.stability, "beta");
    let core = api_doc("auth.read_token_file").expect("core API doc");
    assert_eq!(core.stability, "internal");
}

#[test]
fn invoke_pipeline_round_trip_through_public_surface() {
    let mut rt = SecureRuntime::new();
    let owner = SecureActor::Owner;
    let plugin = SecureActor::Plugin("p1".to_string());

    let health = rt.invoke(&owner, "launcher.boot.health_probe", "launcher", &json!({}), Transport::InProcess);
    assert_eq!(health["ok"], true);
    for field in RESPONSE_FIELDS {
        assert!(health.get(*field).is_some(), "missing field {}", field);
    }
    assert_eq!(health["result"]["catalog_valid"], true);
    assert_eq!(health["result"]["docs_valid"], true);

    let denied = rt.invoke(&plugin, "route.table.read", "route", &json!({}), Transport::InProcess);
    assert_eq!(denied["allowed"], false);
    assert_eq!(denied["code"], "denied_uncertified");

    let pending = rt.invoke(&owner, "cli.command.delete", "cli.cmd.demo", &json!({}), Transport::InProcess);
    assert_eq!(pending["code"], "needs_confirmation");
    let pid = pending["pending_id"].as_str().expect("pending id");
    assert_eq!(rt.pending_list(&owner)["count"], 1);
    assert_eq!(rt.approve_pending(&plugin, pid), Err(kcu_core::plugins::SecureError::PluginCannotConfirm));
    rt.approve_pending(&owner, pid).expect("owner approves");
    let done = rt.invoke(&owner, "cli.command.delete", "cli.cmd.demo", &json!({}), Transport::InProcess);
    assert_eq!(done["ok"], true);
    assert_eq!(done["result"]["deleted"], true);

    let cred = rt.invoke(
        &plugin,
        "auth.use_credential",
        "curseforge",
        &json!({ "scope": "curseforge", "operation": "sign_request" }),
        Transport::OwnLocalBroker,
    );
    assert_eq!(cred["ok"], true);
    assert!(cred["result"]["token"].is_null());
    assert_eq!(cred["result"]["transport"], "own_local_broker");
}

#[test]
fn custom_handler_registry_is_catalogue_bound() {
    fn echo(call: &ApiCall) -> Result<serde_json::Value, InvokeError> {
        Ok(json!({ "api": call.api, "params": call.params }))
    }
    let mut reg = HandlerRegistry::builtin();
    let before = reg.len();
    assert!(reg.register("instance.list", echo));
    assert_eq!(reg.len(), before + 1);
    assert!(!reg.register("not.in.catalog", echo));

    let mut rt = SecureRuntime::new();
    let owner = SecureActor::Owner;
    let out = rt.invoke_with(
        &reg,
        &owner,
        "instance.list",
        "instances",
        &json!({ "page": 1 }),
        Transport::InProcess,
    );
    assert_eq!(out["ok"], true);
    assert_eq!(out["result"]["api"], "instance.list");
    assert_eq!(out["result"]["params"]["page"], 1);
}
