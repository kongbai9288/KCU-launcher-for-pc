//! 103 research step: plugin package contract, ABI descriptor and model
//! request/response shapes.
//!
//! This module is a *draft data layer only*. It parses and validates JSON; it
//! does not load a library, call init, register anything into the 102 runtime,
//! or execute a model. Shapes here follow published plugin contracts:
//!   - package fields: Extism Manifest, VS Code extension manifest, Arcade
//!     plugin.json / WIT package versioning
//!   - declared permissions vs grants: Arcade, Extism, VS Code capabilities
//!   - ABI negotiation: native DLL descriptors, cbSize, abi_stable prefix types
//!   - translate: DeepL / LibreTranslate
//!   - rank: Cohere Rerank v2
use crate::plugins::util::{valid_id, valid_locale};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA_VERSION: &str = "1";
pub const API_VERSION: &str = "1";
pub const ABI_VERSION: u32 = 1;
pub const ABI_STRUCT_SIZE_V1: u32 = 48;
pub const ABI_STRUCT_SIZE_V2: u32 = 64;
pub const MAX_ID_BYTES: usize = 96;
pub const MAX_VERSION_BYTES: usize = 32;
pub const MAX_NAME_BYTES: usize = 128;
pub const MAX_CONTRIBUTES: usize = 64;
pub const MAX_CAPABILITIES: usize = 32;
pub const MAX_DEPENDS: usize = 32;
pub const MAX_ACTIVATION: usize = 32;
pub const MAX_CONFIG_ENTRIES: usize = 32;
pub const MAX_TEXTS: usize = 1024;
pub const MAX_TEXT_BYTES: usize = 128 * 1024;
pub const MAX_DOCUMENTS: usize = 1000;
pub const MAX_DOC_BYTES: usize = 16 * 1024;

pub const ENTRY_KINDS: &[&str] = &["native", "wasm"];
pub const CONTRIBUTION_KINDS: &[&str] = &[
    "commands", "apis", "overlays", "locales", "models", "panels", "settings",
];
pub const MODEL_SLOT_IDS: &[&str] = &["model.translate", "model.rank"];
pub const ALLOWED_CAPABILITIES: &[&str] = &[
    "host.uuid.v5",
    "host.semver.matches",
    "host.json.canonical",
    "host.hash.identity",
    "host.time.unix",
    "plugin.bus.send",
    "plugin.bus.subscribe",
    "window.overlay",
    "i18n.pack",
    "model.translate",
    "model.rank",
];
pub const LIMIT_KEYS: &[(&str, i64)] = &[
    ("timeout_ms", 30_000),
    ("deadline_ms", 2_000),
    ("max_pages", 1_024),
    ("max_payload_bytes", 1_048_576),
    ("max_var_bytes", 65_536),
    ("fuel", 25_000_000),
    ("max_input_items", 1_024),
    ("max_output_bytes", 8_388_608),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Activation {
    Startup,
    Command(String),
    Api(String),
    View(String),
    Model(String),
}

impl Activation {
    pub fn code(&self) -> &'static str {
        match self {
            Activation::Startup => "onStartup",
            Activation::Command(_) => "onCommand",
            Activation::Api(_) => "onApi",
            Activation::View(_) => "onView",
            Activation::Model(_) => "onModel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contribution {
    pub kind: String,
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginManifest {
    pub schema_version: String,
    pub api_version: String,
    pub id: String,
    pub version: String,
    pub name: String,
    pub dir_binding: String,
    pub component_sha256: String,
    pub entry: String,
    pub activation: Vec<Activation>,
    pub contributes: Vec<Contribution>,
    pub capabilities: Vec<String>,
    pub grants: Vec<String>,
    pub depends_on: Vec<String>,
    pub limits: BTreeMap<String, i64>,
    pub config: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    BadJson,
    MissingField,
    BadSchemaVersion,
    BadApiVersion,
    BadId,
    BadVersion,
    BadDirBinding,
    BadHash,
    BadEntry,
    BadActivation,
    BadContribution,
    GrantEscalation,
    UnknownCapability,
    TooMany,
    BadLimit,
    BadDependency,
}

impl ManifestError {
    pub fn code(&self) -> &'static str {
        match self {
            ManifestError::BadJson => "bad_json",
            ManifestError::MissingField => "missing_field",
            ManifestError::BadSchemaVersion => "bad_schema_version",
            ManifestError::BadApiVersion => "bad_api_version",
            ManifestError::BadId => "bad_id",
            ManifestError::BadVersion => "bad_version",
            ManifestError::BadDirBinding => "bad_dir_binding",
            ManifestError::BadHash => "bad_hash",
            ManifestError::BadEntry => "bad_entry",
            ManifestError::BadActivation => "bad_activation",
            ManifestError::BadContribution => "bad_contribution",
            ManifestError::GrantEscalation => "grant_escalation",
            ManifestError::UnknownCapability => "unknown_capability",
            ManifestError::TooMany => "too_many",
            ManifestError::BadLimit => "bad_limit",
            ManifestError::BadDependency => "bad_dependency",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestReject {
    pub code: ManifestError,
    pub field: String,
}

fn reject(code: ManifestError, field: &str) -> ManifestReject {
    ManifestReject { code, field: field.to_string() }
}

fn str_field<'a>(v: &'a Value, key: &str) -> Result<&'a str, ManifestReject> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| reject(ManifestError::MissingField, key))
}

fn str_list(v: &Value, key: &str) -> Result<Vec<String>, ManifestReject> {
    let arr = v
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| reject(ManifestError::MissingField, key))?;
    let mut out = Vec::new();
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| reject(ManifestError::BadContribution, key))?;
        out.push(s.to_string());
    }
    Ok(out)
}

/// Reverse-domain id: lowercase segments joined by dots, no empty segment,
/// no underscore, no uppercase. Mirrors wasmnest's validate_plugin_id and
/// VS Code's `${publisher}.${name}` convention.
pub fn valid_reverse_domain_id(s: &str) -> bool {
    if s.is_empty() || s.len() > MAX_ID_BYTES || !s.is_ascii() {
        return false;
    }
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn valid_sha256_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn parse_activation(raw: &str) -> Result<Activation, ManifestReject> {
    if raw == "onStartup" {
        return Ok(Activation::Startup);
    }
    let (prefix, value) = raw
        .split_once(':')
        .ok_or_else(|| reject(ManifestError::BadActivation, "activationEvents"))?;
    if value.is_empty() || !valid_id(value) {
        return Err(reject(ManifestError::BadActivation, "activationEvents"));
    }
    match prefix {
        "onCommand" => Ok(Activation::Command(value.to_string())),
        "onApi" => Ok(Activation::Api(value.to_string())),
        "onView" => Ok(Activation::View(value.to_string())),
        "onModel" => {
            if !MODEL_SLOT_IDS.contains(&value) {
                return Err(reject(ManifestError::BadActivation, "activationEvents"));
            }
            Ok(Activation::Model(value.to_string()))
        }
        _ => Err(reject(ManifestError::BadActivation, "activationEvents")),
    }
}

fn parse_contributions(v: &Value) -> Result<Vec<Contribution>, ManifestReject> {
    let arr = v
        .get("contributes")
        .and_then(Value::as_array)
        .ok_or_else(|| reject(ManifestError::MissingField, "contributes"))?;
    if arr.len() > MAX_CONTRIBUTES {
        return Err(reject(ManifestError::TooMany, "contributes"));
    }
    let mut out = Vec::new();
    for item in arr {
        let kind = item
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| reject(ManifestError::BadContribution, "contributes.kind"))?;
        if !CONTRIBUTION_KINDS.contains(&kind) {
            return Err(reject(ManifestError::BadContribution, "contributes.kind"));
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| reject(ManifestError::BadContribution, "contributes.name"))?;
        if !valid_id(name) {
            return Err(reject(ManifestError::BadContribution, "contributes.name"));
        }
        let summary = item
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if summary.len() > MAX_NAME_BYTES {
            return Err(reject(ManifestError::TooMany, "contributes.summary"));
        }
        out.push(Contribution {
            kind: kind.to_string(),
            name: name.to_string(),
            summary,
        });
    }
    Ok(out)
}

fn parse_limits(v: &Value) -> Result<BTreeMap<String, i64>, ManifestReject> {
    let mut out = BTreeMap::new();
    let Some(obj) = v.get("limits").and_then(Value::as_object) else {
        return Ok(out);
    };
    if obj.len() > LIMIT_KEYS.len() {
        return Err(reject(ManifestError::TooMany, "limits"));
    }
    for (k, val) in obj {
        let Some((_, max)) = LIMIT_KEYS.iter().find(|(name, _)| name == k) else {
            return Err(reject(ManifestError::BadLimit, "limits.key"));
        };
        let Some(n) = val.as_i64() else {
            return Err(reject(ManifestError::BadLimit, "limits.value"));
        };
        if n <= 0 || n > *max {
            return Err(reject(ManifestError::BadLimit, "limits.range"));
        }
        out.insert(k.clone(), n);
    }
    Ok(out)
}

fn parse_config(v: &Value) -> Result<BTreeMap<String, String>, ManifestReject> {
    let mut out = BTreeMap::new();
    let Some(obj) = v.get("config").and_then(Value::as_object) else {
        return Ok(out);
    };
    if obj.len() > MAX_CONFIG_ENTRIES {
        return Err(reject(ManifestError::TooMany, "config"));
    }
    for (k, val) in obj {
        if !valid_id(k) {
            return Err(reject(ManifestError::BadId, "config.key"));
        }
        let Some(s) = val.as_str() else {
            return Err(reject(ManifestError::BadContribution, "config.value"));
        };
        if s.len() > MAX_TEXT_BYTES {
            return Err(reject(ManifestError::TooMany, "config.value"));
        }
        out.insert(k.clone(), s.to_string());
    }
    Ok(out)
}

/// Parse and validate a plugin package manifest. Declaration is not a grant:
/// `grants` must be a subset of `capabilities`, and every capability must be
/// in the host allow-list. Unexpected grants are rejected explicitly.
pub fn parse_manifest(raw: &str) -> Result<PluginManifest, ManifestReject> {
    let v: Value = serde_json::from_str(raw).map_err(|_| reject(ManifestError::BadJson, "$"))?;
    let schema_version = str_field(&v, "schemaVersion")?.to_string();
    if schema_version != SCHEMA_VERSION {
        return Err(reject(ManifestError::BadSchemaVersion, "schemaVersion"));
    }
    let api_version = str_field(&v, "apiVersion")?.to_string();
    if api_version != API_VERSION {
        return Err(reject(ManifestError::BadApiVersion, "apiVersion"));
    }
    let id = str_field(&v, "id")?.to_string();
    if !valid_reverse_domain_id(&id) {
        return Err(reject(ManifestError::BadId, "id"));
    }
    let version = str_field(&v, "version")?.to_string();
    if version.len() > MAX_VERSION_BYTES || semver::Version::parse(&version).is_err() {
        return Err(reject(ManifestError::BadVersion, "version"));
    }
    let name = str_field(&v, "name")?.to_string();
    if name.is_empty() || name.len() > MAX_NAME_BYTES {
        return Err(reject(ManifestError::BadId, "name"));
    }
    let dir_binding = str_field(&v, "dirBinding")?.to_string();
    if dir_binding != id {
        return Err(reject(ManifestError::BadDirBinding, "dirBinding"));
    }
    let component_sha256 = str_field(&v, "componentSha256")?.to_string();
    if !valid_sha256_hex(&component_sha256) {
        return Err(reject(ManifestError::BadHash, "componentSha256"));
    }
    let entry = str_field(&v, "entry")?.to_string();
    if !ENTRY_KINDS.contains(&entry.as_str()) {
        return Err(reject(ManifestError::BadEntry, "entry"));
    }
    let activation_raw = str_list(&v, "activationEvents")?;
    if activation_raw.len() > MAX_ACTIVATION {
        return Err(reject(ManifestError::TooMany, "activationEvents"));
    }
    let mut activation = Vec::new();
    for raw in &activation_raw {
        activation.push(parse_activation(raw)?);
    }
    let contributes = parse_contributions(&v)?;
    let capabilities = str_list(&v, "capabilities")?;
    if capabilities.len() > MAX_CAPABILITIES {
        return Err(reject(ManifestError::TooMany, "capabilities"));
    }
    let allowed: BTreeSet<&str> = ALLOWED_CAPABILITIES.iter().copied().collect();
    if capabilities.iter().any(|c| !allowed.contains(c.as_str())) {
        return Err(reject(ManifestError::UnknownCapability, "capabilities"));
    }
    let grants = str_list(&v, "grants")?;
    let declared: BTreeSet<&str> = capabilities.iter().map(|s| s.as_str()).collect();
    if grants.iter().any(|g| !declared.contains(g.as_str())) {
        return Err(reject(ManifestError::GrantEscalation, "grants"));
    }
    let depends_on = str_list(&v, "dependsOn")?;
    if depends_on.len() > MAX_DEPENDS {
        return Err(reject(ManifestError::TooMany, "dependsOn"));
    }
    if depends_on.iter().any(|d| !valid_reverse_domain_id(d)) {
        return Err(reject(ManifestError::BadDependency, "dependsOn"));
    }
    let limits = parse_limits(&v)?;
    let config = parse_config(&v)?;
    Ok(PluginManifest {
        schema_version,
        api_version,
        id,
        version,
        name,
        dir_binding,
        component_sha256,
        entry,
        activation,
        contributes,
        capabilities,
        grants,
        depends_on,
        limits,
        config,
    })
}

impl PluginManifest {
    pub fn snapshot(&self) -> Value {
        json!({
            "schemaVersion": self.schema_version,
            "apiVersion": self.api_version,
            "id": self.id,
            "version": self.version,
            "entry": self.entry,
            "activation": self.activation.iter().map(|a| a.code()).collect::<Vec<&str>>(),
            "contributes": self.contributes.len(),
            "capabilities": self.capabilities,
            "grants": self.grants,
            "dependsOn": self.depends_on,
            "limits": self.limits,
        })
    }
}

// ---------------------------------------------------------------------------
// ABI descriptor (native DLL path). Rust struct layout is NOT the boundary;
// a descriptor with struct_size + abi_version is, per cbSize convention.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiDescriptor {
    pub struct_size: u32,
    pub abi_version: u32,
    pub plugin_id: String,
    pub plugin_version: String,
    pub init_symbol: String,
    pub shutdown_symbol: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Negotiation {
    AcceptedV1,
    AcceptedV2,
    StructTooSmall,
    VersionMismatch,
    BadDescriptor,
    MissingSymbol,
}

impl Negotiation {
    pub fn code(&self) -> &'static str {
        match self {
            Negotiation::AcceptedV1 => "accepted_v1",
            Negotiation::AcceptedV2 => "accepted_v2",
            Negotiation::StructTooSmall => "struct_too_small",
            Negotiation::VersionMismatch => "version_mismatch",
            Negotiation::BadDescriptor => "bad_descriptor",
            Negotiation::MissingSymbol => "missing_symbol",
        }
    }
    pub fn accepted(&self) -> bool {
        *self == Negotiation::AcceptedV1 || *self == Negotiation::AcceptedV2
    }
}

pub fn parse_abi_descriptor(v: &Value) -> Result<AbiDescriptor, Negotiation> {
    let get_u32 = |k: &str| v.get(k).and_then(Value::as_u64).map(|x| x as u32);
    let get_str = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let struct_size = get_u32("struct_size").ok_or(Negotiation::BadDescriptor)?;
    let abi_version = get_u32("abi_version").ok_or(Negotiation::BadDescriptor)?;
    let plugin_id = get_str("plugin_id").to_string();
    let plugin_version = get_str("plugin_version").to_string();
    let init_symbol = get_str("init_symbol").to_string();
    let shutdown_symbol = get_str("shutdown_symbol").to_string();
    if !valid_reverse_domain_id(&plugin_id) || init_symbol.is_empty() || shutdown_symbol.is_empty() {
        return Err(Negotiation::BadDescriptor);
    }
    Ok(AbiDescriptor {
        struct_size,
        abi_version,
        plugin_id,
        plugin_version,
        init_symbol,
        shutdown_symbol,
    })
}

/// cbSize generation check: new fields may only be appended, never inserted.
/// A descriptor smaller than the v1 layout cannot be walked safely.
pub fn negotiate(host_abi: u32, d: &AbiDescriptor) -> Negotiation {
    if d.abi_version != host_abi {
        return Negotiation::VersionMismatch;
    }
    if d.struct_size < ABI_STRUCT_SIZE_V1 {
        return Negotiation::StructTooSmall;
    }
    if d.init_symbol.is_empty() || d.shutdown_symbol.is_empty() {
        return Negotiation::MissingSymbol;
    }
    if d.struct_size >= ABI_STRUCT_SIZE_V2 {
        Negotiation::AcceptedV2
    } else {
        Negotiation::AcceptedV1
    }
}

// ---------------------------------------------------------------------------
// Model contracts. Pending responses never invent a translation or a score.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractReject {
    pub code: String,
    pub field: String,
}

fn creject(code: &str, field: &str) -> ContractReject {
    ContractReject { code: code.to_string(), field: field.to_string() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateRequest {
    pub texts: Vec<String>,
    pub source_locale: String,
    pub target_locale: String,
    pub format: String,
    pub alternatives: u32,
    pub context: Option<String>,
}

pub fn parse_translate_request(v: &Value) -> Result<TranslateRequest, ContractReject> {
    let arr = v
        .get("text")
        .and_then(Value::as_array)
        .ok_or_else(|| creject("missing_text", "text"))?;
    if arr.is_empty() || arr.len() > MAX_TEXTS {
        return Err(creject("bad_text_count", "text"));
    }
    let mut texts = Vec::new();
    let mut total = 0usize;
    for item in arr {
        let s = item.as_str().ok_or_else(|| creject("bad_text_item", "text"))?;
        total += s.len();
        if total > MAX_TEXT_BYTES {
            return Err(creject("text_too_large", "text"));
        }
        texts.push(s.to_string());
    }
    let source_locale = v
        .get("source_locale")
        .and_then(Value::as_str)
        .unwrap_or("auto")
        .to_string();
    if source_locale != "auto" && !valid_locale(&source_locale) {
        return Err(creject("bad_source_locale", "source_locale"));
    }
    let target_locale = v
        .get("target_locale")
        .and_then(Value::as_str)
        .ok_or_else(|| creject("missing_target_locale", "target_locale"))?
        .to_string();
    if !valid_locale(&target_locale) {
        return Err(creject("bad_target_locale", "target_locale"));
    }
    let format = v
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("text")
        .to_string();
    if format != "text" && format != "html" {
        return Err(creject("bad_format", "format"));
    }
    let alternatives = v
        .get("alternatives")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    if alternatives > 3 {
        return Err(creject("bad_alternatives", "alternatives"));
    }
    let context = v
        .get("context")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    Ok(TranslateRequest {
        texts,
        source_locale,
        target_locale,
        format,
        alternatives,
        context,
    })
}

/// Pending shape keeps request order (DeepL: translations come back in the
/// same order) but leaves `text` null. No translated string is fabricated.
pub fn pending_translate(req: &TranslateRequest) -> Value {
    let rows: Vec<Value> = req
        .texts
        .iter()
        .enumerate()
        .map(|(i, s)| {
            json!({
                "index": i,
                "source_text": s,
                "text": Value::Null,
                "detected_locale": Value::Null,
                "alternatives": [],
            })
        })
        .collect();
    json!({
        "state": "pending_model",
        "provider": Value::Null,
        "source_locale": req.source_locale,
        "target_locale": req.target_locale,
        "format": req.format,
        "translations": rows,
        "rule": "no_fabricated_translation",
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankDocument {
    pub id: String,
    pub text: String,
    pub score: i64,
    pub suspect: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankRequest {
    pub query: String,
    pub documents: Vec<RankDocument>,
    pub top_n: usize,
    pub max_tokens_per_doc: u32,
    pub model: Option<String>,
}

pub fn parse_rank_request(v: &Value) -> Result<RankRequest, ContractReject> {
    let query = v
        .get("query")
        .and_then(Value::as_str)
        .ok_or_else(|| creject("missing_query", "query"))?
        .to_string();
    if query.is_empty() || query.len() > MAX_DOC_BYTES {
        return Err(creject("bad_query", "query"));
    }
    let arr = v
        .get("documents")
        .and_then(Value::as_array)
        .ok_or_else(|| creject("missing_documents", "documents"))?;
    if arr.is_empty() || arr.len() > MAX_DOCUMENTS {
        return Err(creject("bad_document_count", "documents"));
    }
    let mut documents = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let id = match item.get("id").and_then(Value::as_str) {
            Some(s) => s.to_string(),
            None => format!("doc.{}", i),
        };
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if text.len() > MAX_DOC_BYTES {
            return Err(creject("document_too_large", "documents"));
        }
        let score = item.get("score").and_then(Value::as_i64).unwrap_or(0);
        let suspect = item.get("suspect").and_then(Value::as_bool).unwrap_or(false);
        documents.push(RankDocument { id, text, score, suspect });
    }
    let top_n = v
        .get("top_n")
        .and_then(Value::as_u64)
        .unwrap_or(arr.len() as u64) as usize;
    if top_n == 0 || top_n > documents.len() {
        return Err(creject("bad_top_n", "top_n"));
    }
    let max_tokens_per_doc = v
        .get("max_tokens_per_doc")
        .and_then(Value::as_u64)
        .unwrap_or(4096) as u32;
    if max_tokens_per_doc == 0 || max_tokens_per_doc > 4096 {
        return Err(creject("bad_max_tokens_per_doc", "max_tokens_per_doc"));
    }
    let model = v
        .get("model")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    Ok(RankRequest { query, documents, top_n, max_tokens_per_doc, model })
}

/// Cohere v2 semantics: `results` are in reranked order and `index` points
/// back to the submitted document, never to the new rank. Pending order is
/// score-desc / id-asc; `score_milli` stays null until a real model is bound.
pub fn pending_rank(req: &RankRequest) -> Value {
    let mut rows: Vec<(usize, &RankDocument)> = req.documents.iter().enumerate().collect();
    rows.sort_by(|a, b| {
        b.1.score
            .cmp(&a.1.score)
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    let results: Vec<Value> = rows
        .iter()
        .take(req.top_n)
        .map(|(idx, d)| {
            json!({
                "index": idx,
                "id": d.id,
                "score_milli": Value::Null,
                "relevance_score": Value::Null,
            })
        })
        .collect();
    json!({
        "state": "pending_model",
        "provider": Value::Null,
        "query": req.query,
        "results": results,
        "rule": "deterministic_fallback",
        "index_semantics": "submitted_document_index",
    })
}

pub fn contract_snapshot() -> Value {
    json!({
        "schemaVersion": SCHEMA_VERSION,
        "apiVersion": API_VERSION,
        "abiVersion": ABI_VERSION,
        "abiStructSizeV1": ABI_STRUCT_SIZE_V1,
        "entryKinds": ENTRY_KINDS,
        "contributionKinds": CONTRIBUTION_KINDS,
        "modelSlots": MODEL_SLOT_IDS,
        "capabilities": ALLOWED_CAPABILITIES,
        "limits": LIMIT_KEYS.iter().map(|(k, m)| json!({"key": k, "max": m})).collect::<Vec<Value>>(),
        "translateFields": ["text", "source_locale", "target_locale", "format", "alternatives", "context"],
        "rankFields": ["query", "documents", "top_n", "max_tokens_per_doc", "model"],
        "pending": ["pending_model", "no_fabricated_translation", "deterministic_fallback"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Value {
        json!({
            "schemaVersion": "1",
            "apiVersion": "1",
            "id": "com.kcu.alpha",
            "version": "1.0.0",
            "name": "Alpha",
            "dirBinding": "com.kcu.alpha",
            "componentSha256": "a".repeat(64),
            "entry": "native",
            "activationEvents": ["onStartup", "onCommand:plugin.alpha.run", "onModel:model.translate"],
            "contributes": [
                {"kind": "commands", "name": "plugin.alpha.run", "summary": "Run"},
                {"kind": "models", "name": "model.translate", "summary": "Translate"}
            ],
            "capabilities": ["host.uuid.v5", "model.translate"],
            "grants": ["host.uuid.v5"],
            "dependsOn": ["com.kcu.beta"],
            "limits": {"timeout_ms": 5000, "max_payload_bytes": 65536},
            "config": {"mode": "fast"}
        })
    }

    #[test]
    fn a_valid_manifest_parses_and_snapshots_without_secrets() {
        let raw = base().to_string();
        let m = parse_manifest(&raw).unwrap();
        assert_eq!(m.id, "com.kcu.alpha");
        assert_eq!(m.schema_version, SCHEMA_VERSION);
        assert_eq!(m.activation.len(), 3);
        assert_eq!(m.activation[2], Activation::Model("model.translate".to_string()));
        assert_eq!(m.config.get("mode"), Some(&"fast".to_string()));
        let s = m.snapshot();
        assert_eq!(s["grants"][0], "host.uuid.v5");
        assert!(s.get("componentSha256").is_none());
        assert!(s.get("config").is_none());
    }

    #[test]
    fn schema_and_api_versions_are_strings_and_must_match() {
        let mut v = base();
        v["schemaVersion"] = json!("2");
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadSchemaVersion);
        let mut v = base();
        v["apiVersion"] = json!(1);
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::MissingField);
        assert_eq!(parse_manifest("not-json").unwrap_err().code, ManifestError::BadJson);
    }

    #[test]
    fn id_dir_binding_and_version_follow_reverse_domain_convention() {
        assert!(valid_reverse_domain_id("com.kcu.alpha"));
        assert!(!valid_reverse_domain_id("Alpha"));
        assert!(!valid_reverse_domain_id("com..alpha"));
        assert!(!valid_reverse_domain_id("com.kcu_alpha"));
        assert!(!valid_reverse_domain_id("alpha"));
        let mut v = base();
        v["id"] = json!("Alpha");
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadId);
        let mut v = base();
        v["dirBinding"] = json!("com.kcu.other");
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadDirBinding);
        let mut v = base();
        v["version"] = json!("not-semver");
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadVersion);
        let mut v = base();
        v["componentSha256"] = json!("XYZ");
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadHash);
    }

    #[test]
    fn declaration_is_not_a_grant_and_grants_cannot_escalate() {
        let mut v = base();
        v["grants"] = json!(["host.time.unix"]);
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::GrantEscalation);
        let mut v = base();
        v["capabilities"] = json!(["host.fake.evil"]);
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::UnknownCapability);
        let mut v = base();
        v["grants"] = json!([]);
        assert!(parse_manifest(&v.to_string()).is_ok());
    }

    #[test]
    fn activation_and_contributions_are_allow_listed() {
        let mut v = base();
        v["activationEvents"] = json!(["onModel:model.unknown"]);
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadActivation);
        let mut v = base();
        v["contributes"] = json!([{"kind": "evil", "name": "x"}]);
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadContribution);
        let mut v = base();
        v["entry"] = json!("script");
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadEntry);
        let mut v = base();
        v["limits"] = json!({"unknown": 1});
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadLimit);
        let mut v = base();
        v["limits"] = json!({"timeout_ms": 999999});
        assert_eq!(parse_manifest(&v.to_string()).unwrap_err().code, ManifestError::BadLimit);
    }

    #[test]
    fn abi_negotiation_uses_struct_size_and_host_abi() {
        let d = AbiDescriptor {
            struct_size: ABI_STRUCT_SIZE_V1,
            abi_version: ABI_VERSION,
            plugin_id: "com.kcu.alpha".to_string(),
            plugin_version: "1.0.0".to_string(),
            init_symbol: "kcu_plugin_init".to_string(),
            shutdown_symbol: "kcu_plugin_shutdown".to_string(),
        };
        assert_eq!(negotiate(ABI_VERSION, &d), Negotiation::AcceptedV1);
        let mut d2 = d.clone();
        d2.struct_size = ABI_STRUCT_SIZE_V2;
        assert_eq!(negotiate(ABI_VERSION, &d2), Negotiation::AcceptedV2);
        let mut d3 = d.clone();
        d3.struct_size = 8;
        assert_eq!(negotiate(ABI_VERSION, &d3), Negotiation::StructTooSmall);
        let mut d4 = d.clone();
        d4.abi_version = 2;
        assert_eq!(negotiate(ABI_VERSION, &d4), Negotiation::VersionMismatch);
        assert_eq!(negotiate(2, &d4), Negotiation::AcceptedV1);
        assert_eq!(parse_abi_descriptor(&json!({
            "struct_size": 48, "abi_version": 1, "plugin_id": "com.kcu.alpha",
            "init_symbol": "i", "shutdown_symbol": "s"
        })).unwrap().plugin_id, "com.kcu.alpha");
        assert_eq!(parse_abi_descriptor(&json!({})), Err(Negotiation::BadDescriptor));
    }

    #[test]
    fn translate_request_keeps_order_and_pending_never_invents_text() {
        let req = parse_translate_request(&json!({
            "text": ["hello", "world"],
            "target_locale": "zh-CN",
            "source_locale": "auto",
            "format": "text",
            "alternatives": 0
        })).unwrap();
        assert_eq!(req.texts, vec!["hello", "world"]);
        assert_eq!(req.target_locale, "zh-CN");
        let out = pending_translate(&req);
        assert_eq!(out["state"], "pending_model");
        assert_eq!(out["translations"].as_array().map(|v| v.len()), Some(2));
        assert_eq!(out["translations"][0]["index"], 0);
        assert_eq!(out["translations"][1]["source_text"], "world");
        assert!(out["translations"][0]["text"].is_null());
        assert!(out["translations"][1]["text"].is_null());
        assert_eq!(parse_translate_request(&json!({"text": []})).unwrap_err().code, "bad_text_count");
        let bad = parse_translate_request(&json!({"text": ["x"], "target_locale": "中文"}));
        assert_eq!(bad.unwrap_err().code, "bad_target_locale");
    }

    #[test]
    fn rank_results_use_submitted_index_and_never_invent_a_score() {
        let req = parse_rank_request(&json!({
            "query": "what is kcu",
            "documents": [
                {"id": "a", "text": "alpha", "score": 2},
                {"id": "b", "text": "beta", "score": 9},
                {"id": "c", "text": "gamma", "score": 5}
            ],
            "top_n": 2,
            "max_tokens_per_doc": 512
        })).unwrap();
        assert_eq!(req.documents.len(), 3);
        let out = pending_rank(&req);
        assert_eq!(out["state"], "pending_model");
        assert_eq!(out["index_semantics"], "submitted_document_index");
        let rows = out["results"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["index"], 1);
        assert_eq!(rows[0]["id"], "b");
        assert!(rows[0]["relevance_score"].is_null());
        assert!(rows[1]["score_milli"].is_null());
        assert_eq!(parse_rank_request(&json!({"query": "q", "documents": [{}], "top_n": 5})).unwrap_err().code, "bad_top_n");
        assert_eq!(parse_rank_request(&json!({"query": "q", "documents": []})).unwrap_err().code, "bad_document_count");
    }

    #[test]
    fn contract_snapshot_lists_the_draft_surface() {
        let s = contract_snapshot();
        assert_eq!(s["schemaVersion"], SCHEMA_VERSION);
        assert_eq!(s["modelSlots"].as_array().map(|v| v.len()), Some(2));
        assert!(s["capabilities"].as_array().unwrap().len() >= 10);
        assert_eq!(s["rankFields"].as_array().map(|v| v.len()), Some(5));
    }
}
