#!/usr/bin/env python3
"""108 guard: separate model-asset licence declaration + declaration-only wiring."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def read(p):
    return (ROOT / p).read_text(encoding="utf-8", errors="replace")


def fail(reason):
    print("MODEL_ASSETS_GUARD_FAIL reason=" + reason)
    sys.exit(1)


def has(text, needle, tag):
    if needle not in text:
        fail(tag)


lic = read("LICENSE-MODELS.md")
src = read("src/plugins/model_assets.rs")
mod = read("src/plugins/mod.rs")
cli = read("src/plugins/cli.rs")
dec = read("docs/decisions/108-model-assets-and-license-separation.md")
dec109 = read("docs/decisions/109-shipping-modes-and-epic-terms.md")

# 1. The separate licence declaration exists and states the separation.
for a, tag in [
    ("独立汇集", "independent_aggregation"),
    ("不与 GPL-3.0 代码合并为一个衍生作品", "no_gpl_derivative"),
    ("非商业（NC）限制只及于相应", "nc_scope"),
    ("GNU GPL v3", "code_license_named"),
    ("GPLv3 与 CC BY-NC-SA 4.0 不兼容", "incompatibility"),
    ("不含 BY-NC-SA", "cc_one_way_compat_limit"),
    ("免费提供下载不等于用途必然非商业", "free_download_not_nc"),
    ("委托其他模型代工产出", "commissioned_origin"),
    ("c) 2026 EnderLink Bridge contributors", "mit_attribution"),
    ("> 署名: GLM", "glm_text_preserved"),
    ("不是真实存在或已集成的第三方项目", "glm_not_real"),
    ("那个模型的型号叫做 glm", "glm_model_name"),
    ("不新增独立开源许可主体", "glm_no_new_license_subject"),
    ("CC BY-NC-SA 4.0 (CFPA)", "cfpa_license"),
    ("商用需自行确认/换自建语料", "commercial_advice"),
    ("CFPAOrg/Minecraft-Mod-Language-Package", "cfpa_attribution"),
    ("不可再许可、可终止、非排他许可", "epic_clause"),
    ("包内无 LICENSE、无 model card", "onnx_missing_notice"),
    ("标注并不一致", "onnx_license_conflict"),
    ("再分发条款待核", "modmatch_data_unknown"),
    ("按主仓 GPL-3.0", "modmatch_code_gpl"),
    ("本文件不授权该改动", "v1_not_authorized"),
    ("不自行指定许可", "no_self_declared_license"),
    # 109 owner decisions
    ("内置（built_in）", "built_in_decision"),
    ("预留端口（reserved_port）", "reserved_port_decision"),
    ("可选安装（optional_install）", "optional_install_decision"),
    ("灰色不可选但显示", "greyed_but_shown"),
    ("可手动安装", "manual_install"),
    ("EOS 嵌入就行了", "eos_embed"),
    ("保留 epic games 相关的条款", "epic_terms_kept"),
    ("不使用开源许可证", "no_oss_license_for_eos"),
    ("不以 MIT /", "mit_not_covering_sdk"),
    ("不被本文件、GPL-3.0 或 MIT", "epic_not_overridden"),
    ("嵌入", "eos_embed_mark"),
]:
    has(lic, a, tag)

# 2. src stays a pure declaration layer.
for a, tag in [
    ("pub const KCU_MODEL_LICENSE_FILE", "license_file_const"),
    ('"LICENSE-MODELS.md"', "license_file_value"),
    ("pub const MODEL_ASSETS", "asset_table"),
    ("pub struct ModelAssetRegistry", "registry"),
    ("pub fn bind(", "bind"),
    ("pub fn contract(", "contract"),
    ("pub fn status(", "status"),
    ("pub fn snapshot(", "snapshot"),
    ('"runtime_unstarted"', "runtime_unstarted"),
    ('"weights_loaded": false', "no_weights"),
    ('"inference_started": false', "no_inference"),
    ('"no_translation_or_score_invented": true', "no_invention"),
    ("pending_model_until_real_handler_registered", "pending_kept"),
    ("zip/mc-en-zh-onnx-int8-v5/onnx_int8", "onnx_path"),
    ("zip/mc_mt_en_zh_v1", "mc_mt_path"),
    ("zip/modmatch/modmatch", "modmatch_path"),
    ("SLOT_TRANSLATE", "translate_slot"),
    ("SLOT_RANK", "rank_slot"),
    ("request_order_preserved", "103_translate_shape"),
    ("index_refers_to_submitted_order", "103_rank_shape"),
    ("#[cfg(test)]", "unit_tests"),
    # 109 shipping modes
    ("pub enum AssetMode", "asset_mode_enum"),
    ('"built_in"', "mode_built_in"),
    ('"reserved_port"', "mode_reserved_port"),
    ('"optional_install"', "mode_optional_install"),
    ("pub enum PackageDisposition", "package_disposition"),
    ("pub const REPO_PACKAGES", "repo_packages"),
    ("EmbedEosKeepEpicTerms", "embed_eos_disposition"),
    ("DesignDraftNotReal", "glm_design_draft"),
    ("no_open_source_license", "no_oss_license_flag"),
    ("pub fn options(", "options_view"),
    ("pub fn install(", "manual_install_fn"),
    ("pub fn view_for(", "view_for"),
    ('"visible": true', "always_visible"),
    ('"selectable": self.is_installed(id)', "selectable_gate"),
    ('"install_manually": a.mode.installable_manually()', "install_manually_flag"),
    ('"default_greyed_when_missing": true', "greyed_default"),
    ("NotInstalled", "not_installed_code"),
    ("ReservedPortOnly", "reserved_port_code"),
]:
    has(src, a, tag)

# 3. Wiring and CLI are additive; api::v1 untouched.
has(mod, "pub mod model_assets;", "mod_declaration")
has(mod, "pub use model_assets::{", "mod_export")
has(cli, '"model-assets",', "cli_command")
has(cli, "fn cli_108_model_assets_license_separation_and_declaration_only", "cli_test")
has(cli, "fn cli_109_shipping_modes_greyed_option_and_manual_install", "cli_109_test")
has(cli, '"model-options", "model-install"', "cli_109_commands")
has(cli, '"authz", "deploy", "login-bridge", "model-assets"', "existing_commands_kept")
api = read("src/api.rs")
has(api, "pub mod v1 {", "v1_present")
if api.count("pub use ") != 4:
    fail("v1_pub_use_changed")

# 4. src must stay free of CJK literals and credentials.
for f in [ROOT / "src/plugins/model_assets.rs"]:
    body = f.read_text(encoding="utf-8", errors="replace").split("#[cfg(test)]")[0]
    if re.search(r"[\u4e00-\u9fff]", body):
        fail("cn_literal_in_src " + f.name)
    if "gh" + "p_" in body or "x-api-key" in body:
        fail("credential_in_src " + f.name)

# 5. Decision file carries the round and the override note.
has(dec, "108", "decision_round")
has(dec, "106", "106_override_note")
has(dec109, "109", "decision_109_round")
for a, tag in [
    ("mc_mt_en_zh_v1", "built_in_asset"),
    ("mc-en-zh-onnx-int8-v5", "reserved_port_asset"),
    ("modmatch", "optional_install_asset"),
    ("glm", "glm_model_name"),
    ("Epic", "epic_terms"),
    ("不使用开源许可证", "no_oss_license"),
    ("108", "108_override_note"),
]:
    has(dec109, a, "dec109_" + tag)

print("MODEL_ASSETS_GUARD_OK license_separated assets=3 packages=6 modes=109 declaration_only v1_untouched")
