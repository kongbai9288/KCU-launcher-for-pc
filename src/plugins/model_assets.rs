//! 108/109: declarations for the model assets carried in the repository.
//!
//! These assets are an independent aggregation, not a GPL-3.0 derivative of
//! the launcher code. Their licences, attributions and restrictions are
//! recorded separately in LICENSE-MODELS.md. This module only registers what
//! is present, how it is shipped, and which 102 model slot it can serve; it
//! never loads a weight file, never runs inference and never invents a
//! translation or a score.

use crate::plugins::models::{MODEL_SLOTS, SLOT_RANK, SLOT_TRANSLATE};
use serde_json::{json, Value};

pub const KCU_MODEL_LICENSE_FILE: &str = "LICENSE-MODELS.md";
pub const KCU_ASSET_RUNTIME_UNSTARTED: &str = "runtime_unstarted";
pub const KCU_ASSET_STATE_DECLARED: &str = "assets_declared";
pub const KCU_ASSET_ORIGIN: &str = "owner_commissioned_second_model";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    OnnxMarian,
    OnnxMcShortText,
    LogisticRanker,
}

impl AssetKind {
    pub fn code(&self) -> &'static str {
        match self {
            AssetKind::OnnxMarian => "onnx_marian",
            AssetKind::OnnxMcShortText => "onnx_mc_short_text",
            AssetKind::LogisticRanker => "logistic_ranker",
        }
    }
}

/// 109 owner decisions on how each asset is shipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetMode {
    /// The small self-trained package is built into the launcher.
    BuiltIn,
    /// The large ONNX package only reserves the port; it is NOT built in.
    ReservedPort,
    /// Aggregated-search option: shown but greyed out until the user installs
    /// it manually.
    OptionalInstall,
}

impl AssetMode {
    pub fn code(&self) -> &'static str {
        match self {
            AssetMode::BuiltIn => "built_in",
            AssetMode::ReservedPort => "reserved_port",
            AssetMode::OptionalInstall => "optional_install",
        }
    }
    pub fn built_in(&self) -> bool { matches!(self, AssetMode::BuiltIn) }
    pub fn installable_manually(&self) -> bool { matches!(self, AssetMode::OptionalInstall) }
    pub fn reserves_port(&self) -> bool { matches!(self, AssetMode::ReservedPort) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetBindResult {
    Ok,
    UnknownSlot,
    UnknownAsset,
    SlotMismatch,
    NotInstalled,
    ReservedPortOnly,
}

impl AssetBindResult {
    pub fn code(&self) -> &'static str {
        match self {
            AssetBindResult::Ok => "ok",
            AssetBindResult::UnknownSlot => "unknown_slot",
            AssetBindResult::UnknownAsset => "unknown_asset",
            AssetBindResult::SlotMismatch => "slot_mismatch",
            AssetBindResult::NotInstalled => "not_installed",
            AssetBindResult::ReservedPortOnly => "reserved_port_only",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ModelAsset {
    pub id: &'static str,
    pub slot: &'static str,
    pub path: &'static str,
    pub kind: AssetKind,
    pub mode: AssetMode,
    pub license_ref: &'static str,
    pub runtime: &'static str,
    pub files: &'static [&'static str],
}

/// The three asset packages present under zip/ on main. Paths are repository
/// relative; no file is opened by this crate.
pub const MODEL_ASSETS: &[ModelAsset] = &[
    ModelAsset {
        id: "mc-en-zh-onnx-int8-v5",
        slot: SLOT_TRANSLATE,
        path: "zip/mc-en-zh-onnx-int8-v5/onnx_int8",
        kind: AssetKind::OnnxMarian,
        mode: AssetMode::ReservedPort,
        license_ref: "LICENSE-MODELS.md#2-mc-en-zh-onnx-int8-v5",
        runtime: "onnxruntime_marian_sentencepiece",
        files: &[
            "encoder_model.onnx", "decoder_model.onnx",
            "decoder_with_past_model.onnx", "config.json",
            "generation_config.json", "source.spm", "target.spm",
            "vocab.json", "glossary.json", "special_tokens_map.json",
            "tokenizer_config.json",
        ],
    },
    ModelAsset {
        id: "mc_mt_en_zh_v1",
        slot: SLOT_TRANSLATE,
        path: "zip/mc_mt_en_zh_v1",
        kind: AssetKind::OnnxMcShortText,
        mode: AssetMode::BuiltIn,
        license_ref: "LICENSE-MODELS.md#3-mc_mt_en_zh_v1",
        runtime: "onnxruntime_sentencepiece_translation_memory",
        files: &[
            "encoder_int8.onnx", "decoder_int8.onnx", "spm_en.model",
            "spm_zh.model", "tm.tsv.gz", "model_card.json", "translator.rs",
        ],
    },
    ModelAsset {
        id: "modmatch",
        slot: SLOT_RANK,
        path: "zip/modmatch/modmatch",
        kind: AssetKind::LogisticRanker,
        mode: AssetMode::OptionalInstall,
        license_ref: "LICENSE-MODELS.md#4-modmatch",
        runtime: "python_logistic_weights_no_dependencies",
        files: &[
            "README.md", "OUTPUT.md", "ROBUSTNESS.md", "SECURITY.md",
            "STRESS_TEST.md", "data/alias_map.json", "train/weights.json",
        ],
    },
];

/// Disposition of the six packages under zip/. This is a declaration of what
/// the owner decided, not a licence grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageDisposition {
    BuiltInAsset,
    ReservedPortAsset,
    OptionalInstallAsset,
    PatchPending,
    DesignDraftNotReal,
    EmbedEosKeepEpicTerms,
}

impl PackageDisposition {
    pub fn code(&self) -> &'static str {
        match self {
            PackageDisposition::BuiltInAsset => "built_in_asset",
            PackageDisposition::ReservedPortAsset => "reserved_port_asset",
            PackageDisposition::OptionalInstallAsset => "optional_install_asset",
            PackageDisposition::PatchPending => "patch_pending",
            PackageDisposition::DesignDraftNotReal => "design_draft_not_real",
            PackageDisposition::EmbedEosKeepEpicTerms => "embed_eos_keep_epic_terms",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RepoPackage {
    pub id: &'static str,
    pub disposition: PackageDisposition,
    /// EOS-related parts are NOT covered by an open-source licence.
    pub no_open_source_license: bool,
    pub note: &'static str,
}

pub const REPO_PACKAGES: &[RepoPackage] = &[
    RepoPackage { id: "enderlink-bridge", disposition: PackageDisposition::EmbedEosKeepEpicTerms,
        no_open_source_license: true,
        note: "embed_eos_keep_epic_terms_no_open_source_license" },
    RepoPackage { id: "kcu-api-106-changes", disposition: PackageDisposition::PatchPending,
        no_open_source_license: false, note: "patch_pending" },
    RepoPackage { id: "kcu-glm-upload", disposition: PackageDisposition::DesignDraftNotReal,
        no_open_source_license: false, note: "glm_is_the_model_name_not_a_real_project" },
    RepoPackage { id: "mc-en-zh-onnx-int8-v5", disposition: PackageDisposition::ReservedPortAsset,
        no_open_source_license: false, note: "reserved_port_not_built_in" },
    RepoPackage { id: "mc_mt_en_zh_v1", disposition: PackageDisposition::BuiltInAsset,
        no_open_source_license: false, note: "self_trained_built_in" },
    RepoPackage { id: "modmatch", disposition: PackageDisposition::OptionalInstallAsset,
        no_open_source_license: false, note: "aggregated_search_option_greyed_until_installed" },
];

#[derive(Debug, Clone)]
pub struct ModelAssetRegistry {
    bound: std::collections::BTreeMap<String, String>,
    installed: std::collections::BTreeMap<String, bool>,
    audit: Vec<String>,
}

impl Default for ModelAssetRegistry {
    fn default() -> Self { Self::new() }
}

impl ModelAssetRegistry {
    pub fn new() -> Self {
        let mut installed = std::collections::BTreeMap::new();
        for a in MODEL_ASSETS {
            installed.insert(a.id.to_string(), a.mode.built_in());
        }
        Self { bound: std::collections::BTreeMap::new(), installed, audit: Vec::new() }
    }

    pub fn find(id: &str) -> Option<&'static ModelAsset> {
        MODEL_ASSETS.iter().find(|a| a.id == id)
    }

    pub fn for_slot(slot: &str) -> Vec<&'static ModelAsset> {
        MODEL_ASSETS.iter().filter(|a| a.slot == slot).collect()
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.installed.get(id).copied().unwrap_or(false)
    }

    /// A declared asset is always visible. It is selectable only when built
    /// in or manually installed; a missing optional asset is greyed out.
    pub fn view_for(&self, id: &str) -> Option<Value> {
        Self::find(id).map(|a| json!({
            "id": a.id,
            "slot": a.slot,
            "mode": a.mode.code(),
            "visible": true,
            "installed": self.is_installed(id),
            "selectable": self.is_installed(id) && !a.mode.reserves_port(),
            "install_manually": a.mode.installable_manually(),
            "reserved_port_only": a.mode.reserves_port(),
            "label": a.id,
        }))
    }

    /// UI-facing options for a slot: shown-but-greyed is explicit, never
    /// hidden, and never silently selectable.
    pub fn options(&self, slot: &str) -> Value {
        let views: Vec<Value> = Self::for_slot(slot).iter()
            .filter_map(|a| self.view_for(a.id)).collect();
        json!({ "slot": slot, "options": views,
                "always_show": true, "default_greyed_when_missing": true })
    }

    /// Manual install: only an optional-install asset can be flipped by this
    /// entry point. No file is copied and no runtime is started.
    pub fn install(&mut self, id: &str) -> bool {
        let ok = Self::find(id).map(|a| a.mode.installable_manually()).unwrap_or(false);
        if ok { self.installed.insert(id.to_string(), true); }
        self.audit.push(format!(
            "[KCU] model-assets install {} asset={}", if ok { "ok" } else { "refused" }, id
        ));
        ok
    }

    /// Declares which asset serves a slot. This is a declaration only: the
    /// 102 ModelRegistry keeps its deterministic pending_model fallback until
    /// a real handler is registered. Ready asset != ready runtime.
    pub fn bind(&mut self, slot: &str, id: &str) -> AssetBindResult {
        let d = if !MODEL_SLOTS.contains(&slot) {
            AssetBindResult::UnknownSlot
        } else if let Some(a) = Self::find(id) {
            if a.slot != slot {
                AssetBindResult::SlotMismatch
            } else if a.mode.reserves_port() {
                AssetBindResult::ReservedPortOnly
            } else if !self.is_installed(id) {
                AssetBindResult::NotInstalled
            } else {
                self.bound.insert(slot.to_string(), id.to_string());
                AssetBindResult::Ok
            }
        } else {
            AssetBindResult::UnknownAsset
        };
        self.audit.push(format!(
            "[KCU] model-assets bind {} slot={} asset={}", d.code(), slot, id
        ));
        d
    }

    pub fn bound_for(&self, slot: &str) -> Option<&str> {
        self.bound.get(slot).map(String::as_str)
    }

    pub fn status(&self) -> Value {
        json!({
            "license_file": KCU_MODEL_LICENSE_FILE,
            "origin": KCU_ASSET_ORIGIN,
            "assets_declared": MODEL_ASSETS.len(),
            "packages_declared": REPO_PACKAGES.len(),
            "state": KCU_ASSET_STATE_DECLARED,
            "runtime": KCU_ASSET_RUNTIME_UNSTARTED,
            "model_slots_still": "pending_model_until_real_handler_registered",
            "weights_loaded": false,
            "inference_started": false,
            "no_translation_or_score_invented": true,
            "bound": self.bound,
            "installed": self.installed,
            "code_license": "GPL-3.0-only",
            "aggregation": "independent_works_each_keeps_its_own_license",
            "built_in": "mc_mt_en_zh_v1",
            "reserved_port_not_built_in": "mc-en-zh-onnx-int8-v5",
            "optional_install": "modmatch",
            "eos": "embed_keep_epic_terms_no_open_source_license",
            "glm": "design_draft_not_real_model_name_glm",
        })
    }

    /// Host-facing shape, aligned with the 103 draft contracts: translation
    /// keeps request order, ranking indices refer to the submitted order.
    pub fn contract(&self) -> Value {
        json!({
            "model.translate": {
                "request": ["text[]", "target_locale", "source_locale(auto)",
                            "format", "alternatives", "context"],
                "response": ["results[]", "request_order_preserved", "state"],
                "assets": Self::for_slot(SLOT_TRANSLATE).iter().map(|a| a.id).collect::<Vec<&str>>(),
                "built_in": "mc_mt_en_zh_v1",
                "reserved_port_only": "mc-en-zh-onnx-int8-v5",
                "note": "pending_model_means_no_fabricated_translation",
            },
            "model.rank": {
                "request": ["query", "results[]"],
                "response": ["results_in_reranked_order", "index_refers_to_submitted_order", "state"],
                "assets": Self::for_slot(SLOT_RANK).iter().map(|a| a.id).collect::<Vec<&str>>(),
                "option": "aggregated_search_shown_greyed_until_manual_install",
                "note": "pending_score_is_null_not_invented",
            },
            "host_hooks": {
                "load_onnx_sessions": KCU_ASSET_RUNTIME_UNSTARTED,
                "sentencepiece_tokenizers": KCU_ASSET_RUNTIME_UNSTARTED,
                "translation_memory_lookup": KCU_ASSET_RUNTIME_UNSTARTED,
                "python_or_rust_ranker": KCU_ASSET_RUNTIME_UNSTARTED,
            },
            "zero_new_crates": true,
        })
    }

    pub fn snapshot(&self) -> Value {
        let assets: Vec<Value> = MODEL_ASSETS.iter().map(|a| json!({
            "id": a.id,
            "slot": a.slot,
            "path": a.path,
            "kind": a.kind.code(),
            "mode": a.mode.code(),
            "license_ref": a.license_ref,
            "runtime": a.runtime,
            "file_count": a.files.len(),
        })).collect();
        let packages: Vec<Value> = REPO_PACKAGES.iter().map(|p| json!({
            "id": p.id,
            "disposition": p.disposition.code(),
            "no_open_source_license": p.no_open_source_license,
            "note": p.note,
        })).collect();
        json!({
            "assets": assets,
            "packages": packages,
            "slots": MODEL_SLOTS,
            "bound": self.bound,
            "options_translate": self.options(SLOT_TRANSLATE),
            "options_rank": self.options(SLOT_RANK),
            "status": self.status(),
        })
    }

    pub fn audit_lines(&self) -> &[String] { &self.audit }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_assets_cover_both_slots_with_repo_paths() {
        assert_eq!(MODEL_ASSETS.len(), 3);
        assert_eq!(ModelAssetRegistry::for_slot(SLOT_TRANSLATE).len(), 2);
        assert_eq!(ModelAssetRegistry::for_slot(SLOT_RANK).len(), 1);
        for a in MODEL_ASSETS {
            assert!(MODEL_SLOTS.contains(&a.slot));
            assert!(a.path.starts_with("zip/"));
            assert!(!a.files.is_empty());
            assert!(a.license_ref.starts_with("LICENSE-MODELS.md#"));
        }
    }

    #[test]
    fn owner_109_shipping_modes_are_pinned() {
        assert_eq!(ModelAssetRegistry::find("mc_mt_en_zh_v1").unwrap().mode, AssetMode::BuiltIn);
        assert_eq!(ModelAssetRegistry::find("mc-en-zh-onnx-int8-v5").unwrap().mode, AssetMode::ReservedPort);
        assert_eq!(ModelAssetRegistry::find("modmatch").unwrap().mode, AssetMode::OptionalInstall);
        assert_eq!(REPO_PACKAGES.len(), 6);
        let eos = REPO_PACKAGES.iter().find(|p| p.id == "enderlink-bridge").unwrap();
        assert_eq!(eos.disposition, PackageDisposition::EmbedEosKeepEpicTerms);
        assert_eq!(eos.no_open_source_license, true);
        let glm = REPO_PACKAGES.iter().find(|p| p.id == "kcu-glm-upload").unwrap();
        assert_eq!(glm.disposition, PackageDisposition::DesignDraftNotReal);
    }

    #[test]
    fn optional_search_option_is_visible_but_greyed_until_manual_install() {
        let mut r = ModelAssetRegistry::new();
        let v = r.view_for("modmatch").unwrap();
        assert_eq!(v["visible"], true);
        assert_eq!(v["selectable"], false);
        assert_eq!(v["install_manually"], true);
        assert_eq!(v["installed"], false);
        assert_eq!(r.bind("model.rank", "modmatch"), AssetBindResult::NotInstalled);
        assert_eq!(r.install("modmatch"), true);
        let v2 = r.view_for("modmatch").unwrap();
        assert_eq!(v2["selectable"], true);
        assert_eq!(v2["installed"], true);
        assert_eq!(r.bind("model.rank", "modmatch"), AssetBindResult::Ok);
        let o = r.options("model.rank");
        assert_eq!(o["always_show"], true);
        assert_eq!(o["default_greyed_when_missing"], true);
        assert_eq!(o["options"].as_array().map(|a| a.len()), Some(1usize));
        assert_eq!(r.install("mc_mt_en_zh_v1"), false);
    }

    #[test]
    fn built_in_is_selectable_reserved_port_is_not() {
        let mut r = ModelAssetRegistry::new();
        assert_eq!(r.is_installed("mc_mt_en_zh_v1"), true);
        assert_eq!(r.bind("model.translate", "mc_mt_en_zh_v1"), AssetBindResult::Ok);
        assert_eq!(r.bind("model.translate", "mc-en-zh-onnx-int8-v5"), AssetBindResult::ReservedPortOnly);
        let v = r.view_for("mc-en-zh-onnx-int8-v5").unwrap();
        assert_eq!(v["reserved_port_only"], true);
        assert_eq!(v["selectable"], false);
        assert_eq!(v["visible"], true);
    }

    #[test]
    fn bind_is_declaration_only_and_fail_closed() {
        let mut r = ModelAssetRegistry::new();
        assert_eq!(r.bind("model.rank", "nope"), AssetBindResult::UnknownAsset);
        assert_eq!(r.bind("model.nope", "modmatch"), AssetBindResult::UnknownSlot);
        assert_eq!(r.bind("model.rank", "mc_mt_en_zh_v1"), AssetBindResult::SlotMismatch);
        assert_eq!(r.bound_for("model.rank"), None);
        let s = r.status();
        assert_eq!(s["inference_started"].as_bool(), Some(false));
        assert_eq!(s["no_translation_or_score_invented"].as_bool(), Some(true));
        assert_eq!(s["model_slots_still"], "pending_model_until_real_handler_registered");
        assert_eq!(s["code_license"], "GPL-3.0-only");
        assert_eq!(s["built_in"], "mc_mt_en_zh_v1");
        assert_eq!(s["reserved_port_not_built_in"], "mc-en-zh-onnx-int8-v5");
        assert_eq!(s["eos"], "embed_keep_epic_terms_no_open_source_license");
        assert_eq!(s["glm"], "design_draft_not_real_model_name_glm");
        for l in r.audit_lines() { assert!(l.starts_with("[KCU] model-assets ")); }
    }

    #[test]
    fn contract_keeps_103_field_shapes_and_all_hooks_unstarted() {
        let c = ModelAssetRegistry::new().contract();
        assert!(c["model.translate"]["request"].as_array().unwrap().contains(&json!("text[]")));
        assert_eq!(c["model.translate"]["response"][1], "request_order_preserved");
        assert_eq!(c["model.translate"]["built_in"], "mc_mt_en_zh_v1");
        assert_eq!(c["model.translate"]["reserved_port_only"], "mc-en-zh-onnx-int8-v5");
        assert_eq!(c["model.rank"]["response"][1], "index_refers_to_submitted_order");
        assert_eq!(c["model.rank"]["option"], "aggregated_search_shown_greyed_until_manual_install");
        assert_eq!(c["zero_new_crates"].as_bool(), Some(true));
        let h = &c["host_hooks"];
        assert_eq!(h.as_object().map(|m| m.len()), Some(4usize));
        for (_, v) in h.as_object().unwrap() {
            assert_eq!(v.as_str(), Some(KCU_ASSET_RUNTIME_UNSTARTED));
        }
    }

    #[test]
    fn snapshot_lists_every_asset_with_license_ref_and_packages() {
        let s = ModelAssetRegistry::new().snapshot();
        let a = s["assets"].as_array().unwrap();
        assert_eq!(a.len(), 3);
        for x in a {
            assert!(x["license_ref"].as_str().unwrap().contains("LICENSE-MODELS.md"));
            assert!(x["file_count"].as_i64().unwrap() > 0);
            assert!(x["mode"].as_str().is_some());
        }
        assert_eq!(s["packages"].as_array().map(|v| v.len()), Some(6usize));
        assert_eq!(s["slots"].as_array().map(|v| v.len()), Some(2usize));
        assert_eq!(s["options_rank"]["options"][0]["selectable"], false);
    }
}
