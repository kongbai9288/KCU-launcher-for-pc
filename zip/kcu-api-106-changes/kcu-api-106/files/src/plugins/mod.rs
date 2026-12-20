pub mod api_catalog;
pub mod api_docs;
pub mod api_invoke;
pub mod inner_route;
pub mod manifest;
pub mod plugin_net_gate;
pub mod util;
pub mod bus;
pub mod own_registry;
pub mod window_overlay;
pub mod i18n;
pub mod host_bridge;
pub mod models;
pub mod runtime;
pub mod cli;

pub mod api_registry;
pub mod abi;
pub mod fault;
pub mod icon;
pub mod lifecycle;
pub mod identity;
pub mod upgrade;

pub use abi::{AbiVerdict, PluginAbi, ABI_MAJOR, ABI_MINOR};
pub use fault::{handle_fault, FaultAction, PluginFault, StartupPlan};
pub use icon::{PluginIcon, FALLBACK_GLYPH};
pub use identity::{identity_hash, Identity};
pub use lifecycle::{PluginSet, UnloadReport};
pub use upgrade::{decide_upgrade, UpgradeDecision, UpgradeRequest};
pub use api_registry::{
    ApiDescriptor, ApiFn, ApiRegistry, CallOutcome, CallResult, ComposedView,
    OverlayLayer, OverlayResult, PluginApi, Probe, RegisterResult,
};

// 102: cross-plugin runtime, CLI, model slots and host capability bridge.
pub use bus::{MessageBus, PluginMessage, SendOutcome};
pub use cli::{run as cli_run, CliResult, CLI_COMMANDS};
pub use host_bridge::{HostBridge, HostCall, HOST_APIS};
pub use i18n::{I18nResult, PluginI18n, Translation};
pub use models::{ModelOutcome, ModelRegistry, ModelState, ModelResultCode, MODEL_SLOTS, PENDING_MODEL};
pub use own_registry::{OwnRegistry, OwnResult};
pub use runtime::{PluginCtx, PluginRuntime, RuntimeCall};
pub use window_overlay::{WindowLayer, WindowOverlayRegistry, WindowResult, WindowView};

// 103 research step: package / ABI / model contract draft (data layer only).
pub use manifest::{
    contract_snapshot, negotiate as abi_negotiate, parse_abi_descriptor,
    parse_manifest, parse_rank_request, parse_translate_request, pending_rank,
    pending_translate, AbiDescriptor, Activation, Contribution, ContractReject,
    ManifestError, ManifestReject, Negotiation, PluginManifest, RankDocument,
    RankRequest, TranslateRequest, ABI_VERSION, SCHEMA_VERSION,
};

// 105: secure routing, owner certification and the >=200 API catalogue.
pub use api_catalog::{
    by_domain as api_by_domain, by_tier as api_by_tier, all_apis as api_catalog,
    count as api_count, domains as api_domains, route as api_route,
    spec as api_spec, summary as api_summary, validate_apis, ActorTier,
    ApiSpec, ApiTier, RouteDecision, Transport, CATALOG_DOMAIN_COUNT,
    MIN_API_COUNT,
};
pub use inner_route::{
    PendingConfirmation, SecureActor, SecureError, SecureRuntime,
};

// 106: API contract docs and unified invocation pipeline.
pub use api_docs::{
    all_docs as api_docs, describe as api_describe, doc as api_doc,
    doc_count as api_doc_count, validate_docs, ApiDoc, API_DOC_VERSION,
};
pub use api_invoke::{
    params_within_budget, ApiCall, ApiHandler, HandlerRegistry, InvokeError,
    RESPONSE_FIELDS,
};

// 105 research step: separate plugin process + launcher-owned egress gateway
// (policy / protocol data layer only; no process, socket or firewall is started).
pub use plugin_net_gate::{
    parse_net_request, KcuEgressPolicy, KcuFirewallRule, KcuIpcKind, KcuNetDecision,
    KcuNetGate, KcuNetIntent, KcuNetRequest, KcuNetResponse, KcuProcessRole,
    KcuRequestError, KcuRequestReject, KcuUserDataScope, KCU_NET_GATE_ID,
    KCU_NET_REQUEST_ENVELOPE, KCU_NET_RESPONSE_ENVELOPE, KCU_NET_SOLE_EGRESS,
};
