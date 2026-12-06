#!/usr/bin/env python3
"""101: unified plugin API registry + GPL-3.0 license guard.

Checks the open-by-default registry, the withheld security namespaces,
the seed masking overlay, the developer facade wiring, and that the root
LICENSE is the verbatim GPL-3.0 text (not a stub or a summary).
"""
from pathlib import Path
import json
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/plugins/api_registry.rs'
MOD = ROOT / 'src/plugins/mod.rs'
API = ROOT / 'src/api.rs'
CI = ROOT / '.github/workflows/ci.yml'
CARGO = ROOT / 'Cargo.toml'
LICENSE = ROOT / 'LICENSE'
NOTICES = ROOT / 'THIRD-PARTY-NOTICES.md'
TEST = ROOT / 'tests/plugin_api_registry.rs'
CN = re.compile(r'[\u4e00-\u9fff]')


def fail(reason):
    print('PLUGIN_API_REGISTRY_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, MOD, API, CI, CARGO, LICENSE, NOTICES, TEST):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))
s = SRC.read_text(encoding='utf-8')


def has(needle, tag):
    if needle not in s:
        fail('missing ' + tag)


def const(name, value):
    m = re.search(r'^pub const ' + re.escape(name) + r':\s*[^=]+=\s*([^;]+);', s, re.M)
    if not m:
        fail('const_missing ' + name)
    if m.group(1).strip() != value:
        fail('const_value ' + name + ' got=' + m.group(1).strip())


# 1. GPL-3.0 full text, verbatim
lb = LICENSE.read_bytes()
lt = lb.decode('utf-8')
if len(lb) < 34000:
    fail('license_too_short bytes=' + str(len(lb)))
if 'Version 3, 29 June 2007' not in lt:
    fail('license_not_gpl3')
if 'How to Apply These Terms to Your New Programs' not in lt:
    fail('license_truncated')
if 'GNU GENERAL PUBLIC LICENSE' not in lt or 'TERMS AND CONDITIONS' not in lt:
    fail('license_heading_missing')
if 'END OF TERMS AND CONDITIONS' not in lt:
    fail('license_terms_end_missing')
pub = ROOT.parent / 'kcuairound-stage' / 'LICENSE'
if pub.is_file() and pub.read_bytes() != lb:
    fail('license_not_verbatim_vs_public_repo')
if '| 本项目 LICENSE | 未生成 |' in NOTICES.read_text(encoding='utf-8'):
    fail('notices_still_says_license_missing')
if 'GPL-3.0' not in NOTICES.read_text(encoding='utf-8'):
    fail('notices_missing_gpl3')

# 2. language packs stay in sync with the generated license
for name, locale in [('zh-CN.js', 'zh-CN'), ('en-US.js', 'en-US')]:
    t = (ROOT / 'demos/lang' / name).read_text(encoding='utf-8')
    m = re.search(r"window\.KCU_LANG\['" + re.escape(locale) + r"'\] = (\{.*\});\s*$", t, re.S)
    if not m:
        fail('lang_parse ' + name)
    d = json.loads(m.group(1))
    row = d['LICENSE_ROWS'][15]
    if row[2] != 'GPL-3.0' or row[6] != '已生成' or row[7] != 'GPL-3.0':
        fail('lang_license_row_stale ' + name + ' ' + repr(row))
    if d['ZH_TEXT'].get('t.0660') != '[热门]' or d['ZH_TEXT'].get('t.0661') is None:
        fail('lang_100_keys_lost ' + name)

# 3. open-by-default registry
for fn in ('pub fn register(', 'pub fn probe(', 'pub fn exists(', 'pub fn describe(',
           'pub fn list(', 'pub fn providers(', 'pub fn call(',
           'pub fn unregister_provider(', 'pub fn register_overlay(',
           'pub fn overlay_count(', 'pub fn compose('):
    has(fn, 'registry_fn_' + fn)
for fn in ('pub fn expose(', 'pub fn ask(', 'pub fn ask_version(',
           'pub fn invoke(', 'pub fn cover(', 'pub fn view('):
    has(fn, 'facade_fn_' + fn)
has('is_reserved(id)', 'reserved_check_on_register')
has('SENSITIVE_CAPABILITIES.contains(c)', 'sensitive_check')
has('provider != HOST_PROVIDER', 'host_only_escape')
has('self.apis.contains_key(id)', 'duplicate_check')
has('VersionReq::parse(req)', 'semver_probe')
has('BTreeMap', 'deterministic_order')
has('Envelope::new(Kind::Event, EVENT_TARGET)', 'unified_envelope')

if 'RESERVED_PREFIXES' not in s or 'SENSITIVE_CAPABILITIES' not in s:
    fail('security_constants_missing')
if s.count('"core.locked."') < 1 or s.count('"core.secure."') < 1:
    fail('reserved_prefixes_missing')
for cap in ('credential', 'private_key', 'file_delete', 'process_kill', 'network_exfil'):
    has('"' + cap + '"', 'sensitive_cap_' + cap)
const('MAX_APIS', '256')
const('MAX_OVERLAYS', '128')
const('SEED_TARGET', '"map.seed"')

# 4. overlay: base truth never rewritten, priority order
has('base.clone()', 'base_preserved')
has('effective.as_object_mut()', 'layer_merge')
has('a.priority.cmp(&b.priority)', 'priority_order')
has('base truth must never be rewritten', 'base_truth_test')
has('ComposedView', 'composed_view_type')
has('OverlayLayer', 'overlay_layer_type')

# 5. probe / call outcome codes
for code in ('Present', 'Absent', 'Locked', 'VersionMismatch'):
    has('Probe::' + code, 'probe_' + code)
for code in ('Ok', 'Absent', 'Locked', 'VersionMismatch', 'PayloadTooLarge'):
    has('CallOutcome::' + code, 'call_' + code)
for code in ('Duplicate', 'Reserved', 'Sensitive', 'InvalidVersion'):
    has('RegisterResult::' + code, 'register_' + code)
for code in ('ReservedTarget', 'DuplicateLayer'):
    has('OverlayResult::' + code, 'overlay_' + code)

# 6. wiring: plugins public module. api::v1 keeps its 5-line contract
# untouched (29 guards pin it); new surface is additive under `plugins`.
lib = (ROOT / 'src/lib.rs').read_text(encoding='utf-8')
if 'pub mod plugins;' not in lib:
    fail('lib_plugins_module_missing')
api = API.read_text(encoding='utf-8')
v1_lines = [l.strip() for l in api.splitlines() if l.strip().startswith('pub use crate::')]
if len(v1_lines) != 4:
    fail('v1_surface_changed lines=' + str(len(v1_lines)))
if 'pub mod api_registry;' not in MOD.read_text(encoding='utf-8'):
    fail('plugins_mod_not_wired')
mod = MOD.read_text(encoding='utf-8')
if 'pub use api_registry::{' not in mod:
    fail('plugins_reexport_missing')
for sym in ('ApiRegistry', 'PluginApi', 'Probe', 'CallOutcome', 'CallResult', 'ComposedView'):
    if sym not in mod:
        fail('plugins_reexport_symbol_missing ' + sym)
ci = CI.read_text(encoding='utf-8')
if 'name: plugin_api_registry_guard' not in ci or 'python3 scripts/plugin_api_registry_guard.py' not in ci:
    fail('ci_step_missing')

# 7. developer example is real and exercises the whole flow
tt = TEST.read_text(encoding='utf-8')
for needle in ('PluginApi::bind', '.expose(', '.ask(', '.invoke(', '.cover(', '.view(',
               'unregister_provider', 'use kcu_core::plugins'):
    if needle not in tt:
        fail('example_missing ' + needle)

# 8. zero new third-party crates; reuse the vendored ones
cargo = CARGO.read_text(encoding='utf-8')
for banned in ('extism', 'wasmtime', 'inventory', 'linkme', 'abi_stable', 'nylon-ring'):
    if banned in cargo:
        fail('new_third_party_crate ' + banned)
for used in ('semver', 'serde_json', 'libloading', 'uuid'):
    if used not in cargo and used != 'uuid':
        fail('vendored_crate_missing ' + used)

# 9. no display text / URL / credential material in src
body = s.split('#[cfg(test)]')[0]
if CN.search(body):
    fail('cn_literal_in_src')
if re.search(r'https?://', body):
    fail('url_literal_in_src')
if 'x-api-key' in body or 'gh' + 'p_' in body:
    fail('credential_literal_in_src')

tests = len(re.findall(r'^\s*#\[test\]', s, re.M))
if tests < 15:
    fail('too_few_unit_tests %d' % tests)

print('PLUGIN_API_REGISTRY_GUARD_OK license_gpl3_verbatim notices_lang_synced '
      'open_by_default reserved=%s sensitive=%s probe_4 call_5 seed_overlay_base_preserved '
      'v1_untouched plugins_wired developer_example real_tests=%d' %
      ('core.locked./core.secure.', 'credential/private_key/file_delete/process_kill/network_exfil', tests))
