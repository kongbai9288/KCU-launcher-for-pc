#!/usr/bin/env python3
"""100: feature 34 guard (mod download first row + related enumerable rules).

Checks the Rust data layer, the wiring and the absence of hard-coded
upstream values. Documents and demos live in the public kcuairound repo;
this guard only needs program files so the main repo stays minimal.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/core/mod_download.rs'
MOD = ROOT / 'src/core/mod.rs'
BOOT = ROOT / 'src/core/boot.rs'
CI = ROOT / '.github/workflows/ci.yml'
CARGO = ROOT / 'Cargo.toml'


def fail(reason):
    print('MOD_DOWNLOAD_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, MOD, BOOT, CI, CARGO):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))
s = SRC.read_text(encoding='utf-8')


def const(name, value):
    m = re.search(r'^pub const ' + re.escape(name) + r':\s*[^=]+=\s*([^;]+);', s, re.M)
    if not m:
        fail('const_missing ' + name)
    if m.group(1).strip() != value:
        fail('const_value ' + name + ' got=' + m.group(1).strip())


def has(needle, tag):
    if needle not in s:
        fail('missing ' + tag)


# 1. feature 34: first row only when loader selected and not installed
has('pub fn first_row_plan(', 'first_row_plan')
has('FirstRowKind::InstallLoader', 'install_loader_row')
has('FirstRowKind::FabricApi', 'fabric_api_row')
has('loader_installed || content_version_installed', 'first_row_guard')
has('loader == "fabric"', 'fabric_companion_condition')
has('loader == "cleanroom"', 'cleanroom_condition')
for m in ('direct', 'mmc_instance', 'relauncher'):
    has('"' + m + '"', 'cleanroom_method_' + m)
const('CLEANROOM_DIRECT', '"direct"')
has('pub const CLEANROOM_FALLBACKS', 'cleanroom_fallbacks')

# 2. pinned toolbar + separate settings panel
has('pub fn toolbar_is_pinned()', 'toolbar_pinned')
if not re.search(r'pub fn toolbar_is_pinned\(\) -> bool \{\s*true\s*\}', s):
    fail('toolbar_pinned_true')
for f in ('categories', 'search', 'platform', 'loader', 'mc_version', 'sort'):
    has('"' + f + '"', 'toolbar_field_' + f)
for k in ('page_size', 'skeleton', 'back_to_last', 'history_glance',
          'hover_scroll_max', 'favorite_default_folder', 'dependency_depth',
          'quick_download_platform', 'reuse_first_result', 'cn_lookup',
          'mirror_cn', 'region_notice', 'combine_downloads', 'hot_badge'):
    has('"' + k + '"', 'settings_key_' + k)
has('pub fn open_panel(&mut self)', 'open_panel')
has('pub fn close_panel(&mut self)', 'close_panel')

# 3. page caps and duplicate-result guards
const('CF_PAGE_MAX', '50')
const('MR_PAGE_MAX', '100')
const('CF_INDEX_LIMIT', '10_000')
has('filter_changed || sort_changed', 'filter_sort_guard')
has('filter_or_sort_changed_mid_scroll', 'rebuild_degrade')
has('index_not_advancing', 'index_degrade')
has('cf_index_limit', 'cf_limit_degrade')
has('pub fn next_page(', 'next_page')

# 4. progressive reveal 2 / 20
const('REVEAL_EMPTY_BATCH', '2')
const('REVEAL_WARMUP', '20')
const('REVEAL_FULL_BATCH', '20')
has('pub fn reveal_plan(', 'reveal_plan')

# 5. download count formatting and split/combine
const('UNIT_K', '1_000')
has('pub fn format_downloads(', 'format_downloads')
has('pub fn downloads_view(', 'downloads_view')
has('pub fn card_view(', 'card_view')
has('LOADER_FIELDS_FADE_AFTER', 'loader_fade')
has('loader_hover_scroll_allowed', 'hover_scroll_speed_guard')

# 6. indeterminate line, restricted guide, favorites, dependencies
has('pub fn line_on_start(', 'line_start')
has('pub fn line_on_complete(', 'line_complete')
has('indeterminate: true', 'indeterminate_line')
has('pub enum RestrictedState', 'restricted_state')
has('pub fn create_folder(', 'create_folder')
has('pub fn rename_folder(', 'rename_folder')
has('pub fn dependency_layers(', 'dependency_layers')
has('pub fn disperse_suspects', 'disperse_suspects')
const('MIN_DISPERSE_SPAN', '3')

# 7. default platform, region notice, hot badge, compat layer, pending models
const('QUICK_DOWNLOAD_DEFAULT', '"modrinth"')
const('HOT_BADGE_KEY', '"t.0660"')
const('REGION_NOTICE_KEY', '"t.0661"')
has('pub fn quick_download_platform(', 'quick_download')
has('REGION_NOTICE_KEY', 'region_notice_key')
has('pub fn cross_loader_visible(', 'compat_layer')
const('MODEL_STATE', '"pending_model"')
has('pub fn model_hook_state(', 'model_hook')
# display strings must stay in the language packs, not in src
LANG = ROOT / 'demos/lang/zh-CN.js'
if not LANG.is_file():
    fail('lang_missing')
lt = LANG.read_text(encoding='utf-8')
lm = re.search(r'"ZH_TEXT":\{(.*?)\}', lt, re.S)
if not lm:
    fail('zh_text_missing')
zh_text = dict(re.findall(r'"(t\.\d+)":"((?:[^"\\]|\\.)*)"', lm.group(1)))
if zh_text.get('t.0660') != '[热门]':
    fail('hot_badge_real_brackets')
if zh_text.get('t.0661') != '请注意curseforge官方的链接有可能在你所在的地区或国家不可用':
    fail('region_notice_verbatim')
if re.search(r'[\u4e00-\u9fff]', s.split('#[cfg(test)]')[0]):
    fail('cn_literal_in_src')
has('pub fn cn_lookup', 'cn_lookup_interface')
const('CN_TABLE_HINT', '"hmcl_addon_mod_csv"')
has('pub const CONTENT_KINDS', 'content_kinds')
has('pub fn category_scope', 'category_scope')
has('pub fn back_to_top_enabled', 'back_to_top')
has('pub fn should_prefetch', 'prefetch')
has('pub fn sponsor_visible', 'sponsor_visible')
has('pub fn detail_shows_author', 'detail_author')
const('PLATFORM_BOTH', '"both"')
const('FEATURED_SLOTS', '4')
const('PREFETCH_THRESHOLD', '6')
const('QUICK_DOWNLOAD_KEEPS_PREVIEW', 'true')
has('pub const DETAIL_FIELDS', 'detail_fields')
for fn in ('pub fn hot_rows', 'pub fn ordered_first_screen',
           'pub fn translate_phase', 'pub fn translate_next',
           'pub fn glance_rank', 'pub fn glance_order',
           'pub fn should_show_back_to_last'):
    has(fn, 'doc34_fn_' + fn)
has('FirstRowKind::HotMod', 'hot_mod_variant')
has('RowOrigin::HotTable', 'hot_table_origin')
has('TranslatePhase::HanRebound', 'han_rebound_phase')
has('TranslatePhase::DirectShow', 'fast_scroll_cancel')
has('TRANSLATE_TASK_MOD', 'translate_task_switch')
const('MAX_HOT_ROWS', '4')
const('GLANCE_MAX_ENTRIES', '24')
for k in ('back_to_top', 'featured_pinned', 'prefetch_threshold',
          'quick_no_preview_break', 'sponsor_on_present', 'category_scope',
          'detail_author'):
    has('"' + k + '"', 'settings_key_' + k)
const('MAX_DEPENDENCY_DEPTH', '8')

# 8. no URL / no endpoint / no credential material in the data layer
if re.search(r'https?://', s):
    fail('url_literal_in_src')
if re.search(r'x-api-key', s):
    fail('key_material_in_src')
if 'C:\\' in s or 'C:/' in s:
    fail('hardcoded_windows_path')

# 9. unified envelope + protected files + atomic write
has('pub fn state_change(', 'state_change')
has('EVENT_TARGET', 'event_target')
has('pub fn atomic_write(', 'atomic_write')
has('pub fn protected_files()', 'protected_files')
has('PROTECTED_FILES', 'protected_files_ref')

# 10. wiring
if 'pub mod mod_download;' not in MOD.read_text(encoding='utf-8'):
    fail('mod_rs_not_wired')
if '"core.mod_download"' not in BOOT.read_text(encoding='utf-8'):
    fail('boot_not_wired')
ci = CI.read_text(encoding='utf-8')
if 'name: mod_download_guard' not in ci or 'python3 scripts/mod_download_guard.py' not in ci:
    fail('ci_step_missing')

# 11. zero new third-party crates
cargo = CARGO.read_text(encoding='utf-8')
if 'reqwest' in cargo or 'ureq' in cargo or 'downloader' in cargo:
    fail('new_third_party_crate')

# 12. test count is derived, not hard-coded
tests = len(re.findall(r'^\s*#\[test\]', s, re.M))
if tests < 30:
    fail('too_few_unit_tests %d' % tests)

print('MOD_DOWNLOAD_GUARD_OK feature34_first_row fabric_api cleanroom_direct+2_fallback '
      'toolbar_pinned settings_panel cf50_mr100 index_guard reveal_2_20 unit_k '
      'hot_bracket region_notice compat_layer model_pending zero_new_crate tests=%d' % tests)
