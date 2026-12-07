#!/usr/bin/env python3
"""102: plugin runtime guard.

Checks the cross-plugin bus, per-plugin registries, window overlays,
localization, host capability bridge, translation/ranking model slots,
the CLI, and that 101 / the stable API surface / the license were not
touched. Every check is a structural anchor, not a re-run of the tests.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
PL = ROOT / 'src/plugins'
MOD = PL / 'mod.rs'
API = ROOT / 'src/api.rs'
CARGO = ROOT / 'Cargo.toml'
CI = ROOT / '.github/workflows/ci.yml'
LICENSE = ROOT / 'LICENSE'
BIN = ROOT / 'src/bin/kcu_pluginctl.rs'
TEST = ROOT / 'tests/plugin_runtime.rs'
CN = re.compile(r'[\u4e00-\u9fff]')

MODULES = ['util.rs', 'bus.rs', 'own_registry.rs', 'window_overlay.rs',
           'i18n.rs', 'host_bridge.rs', 'models.rs', 'runtime.rs', 'cli.rs']


def fail(reason):
    print('PLUGIN_RUNTIME_GUARD_FAIL reason=' + reason)
    sys.exit(1)


sources = {}
for name in MODULES:
    p = PL / name
    if not p.is_file():
        fail('module_missing ' + name)
    sources[name] = p.read_text(encoding='utf-8')
s = '\n'.join(sources.values())


def has(needle, tag, where=None):
    text = where if where is not None else s
    if needle not in text:
        fail('missing ' + tag)


# --- 1. wiring -------------------------------------------------------------
mod = MOD.read_text(encoding='utf-8')
for name in MODULES:
    has('pub mod ' + name[:-3] + ';', 'mod_declare_' + name, mod)
for sym in ('PluginRuntime', 'PluginCtx', 'RuntimeCall', 'MessageBus', 'HostBridge',
            'ModelRegistry', 'OwnRegistry', 'WindowOverlayRegistry', 'PluginI18n',
            'CliResult', 'CLI_COMMANDS', 'MODEL_SLOTS', 'PENDING_MODEL'):
    has(sym, 'reexport_' + sym, mod)
has('pub mod api_registry;', '101_module_still_declared', mod)
has('pub use api_registry::{', '101_reexport_still_there', mod)

# Stable API surface stays exactly as 101 left it.
api = API.read_text(encoding='utf-8')
v1_lines = [l.strip() for l in api.splitlines() if l.strip().startswith('pub use crate::')]
if len(v1_lines) != 4:
    fail('v1_surface_changed lines=' + str(len(v1_lines)))
if 'WHITELIST' not in (ROOT / 'scripts/api_guard.py').read_text(encoding='utf-8'):
    fail('api_guard_whitelist_lost')

# License stays verbatim GPL-3.0.
lb = LICENSE.read_bytes()
if len(lb) != 35149 or b'Version 3, 29 June 2007' not in lb:
    fail('license_changed')
if 'END OF TERMS AND CONDITIONS' not in lb.decode('utf-8'):
    fail('license_truncated')

# --- 2. cross-plugin messaging, blacklist, directed routing ----------------
bus = sources['bus.rs']
for fn in ('pub fn send(', 'pub fn send_dedup(', 'pub fn broadcast(', 'pub fn poll(',
           'pub fn drain(', 'pub fn deny(', 'pub fn allow(', 'pub fn global_deny(',
           'pub fn is_blocked(', 'pub fn set_alias(', 'pub fn resolve(',
           'pub fn subscribe(', 'pub fn set_quota(', 'pub fn take(',
           'pub fn audit(', 'pub fn unload(', 'pub fn snapshot('):
    has(fn, 'bus_fn_' + fn, bus)
for code in ('Delivered', 'Blocked', 'QuotaExhausted', 'PayloadTooLarge',
             'InboxFull', 'UnknownAlias', 'Duplicate'):
    has('SendOutcome::' + code, 'bus_outcome_' + code, bus)
has('Envelope::new(Kind::Event, BUS_TARGET)', 'bus_unified_envelope', bus)
has('audit_line(', 'bus_code_only_audit', bus)
has('MAX_INBOX', 'bus_bounded_inbox', bus)

# --- 3. per-plugin private registry ----------------------------------------
own = sources['own_registry.rs']
for fn in ('pub fn set(', 'pub fn get(', 'pub fn keys(', 'pub fn remove(',
           'pub fn publish(', 'pub fn unpublish(', 'pub fn read_shared(',
           'pub fn unload(', 'pub fn snapshot('):
    has(fn, 'own_fn_' + fn, own)
has('is_withheld(key)', 'own_withheld_keys', own)
has('MAX_KEYS_PER_PLUGIN', 'own_bounded', own)

# --- 4. window overlay -----------------------------------------------------
win = sources['window_overlay.rs']
for fn in ('pub fn add(', 'pub fn compose(', 'pub fn remove(', 'pub fn unload('):
    has(fn, 'window_fn_' + fn, win)
for field in ('click_through', 'opacity', 'rect', 'z'):
    has('pub ' + field, 'window_field_' + field, win) if field != 'z' else has('pub z:', 'window_field_z', win)
has('reserved_window(', 'window_reserved_check', win)
has('a.z.cmp(&b.z)', 'window_z_order', win)
has('MAX_WINDOW_LAYERS', 'window_bounded', win)

# --- 5. localization -------------------------------------------------------
i18n = sources['i18n.rs']
for fn in ('pub fn register_pack(', 'pub fn remove_pack(', 'pub fn load_host_entries(',
           'pub fn translate(', 'pub fn t(', 'pub fn locales(', 'pub fn unload('):
    has(fn, 'i18n_fn_' + fn, i18n)
for source in ('pack', 'pack_fallback', 'host', 'host_fallback', 'key'):
    has('"' + source + '"', 'i18n_source_' + source, i18n)
has('starts_with(&prefix)', 'i18n_owner_namespace', i18n)
has('DEFAULT_LOCALE', 'i18n_fallback_locale', i18n)

# --- 6. host capability bridge ---------------------------------------------
hb = sources['host_bridge.rs']
for api_id in ('host.uuid.v5', 'host.semver.matches', 'host.json.canonical',
               'host.hash.identity', 'host.time.unix'):
    has('"' + api_id + '"', 'host_api_' + api_id, hb)
has('derive_id(name)', 'host_reuses_uuid_crate', hb)
has('identity_hash(id)', 'host_reuses_hash_crate', hb)
has('semver::VersionReq::parse', 'host_reuses_semver_crate', hb)
has('serde_json::to_string', 'host_reuses_json_crate', hb)
for fn in ('pub fn install(', 'pub fn grant(', 'pub fn revoke(',
           'pub fn revoke_all(', 'pub fn is_granted(', 'pub fn call('):
    has(fn, 'host_fn_' + fn, hb)
has('permission_denied', 'host_capability_gate', hb)
has('WILDCARD_GRANT', 'host_wildcard_grant', hb)

# --- 7. translation / ranking model slots ----------------------------------
models = sources['models.rs']
for slot in ('model.translate', 'model.rank'):
    has('"' + slot + '"', 'model_slot_' + slot, models)
for fn in ('pub fn register(', 'pub fn state(', 'pub fn invoke(', 'pub fn unload('):
    has(fn, 'model_fn_' + fn, models)
for sym in ('PENDING_MODEL', 'READY_MODEL', 'FALLBACK_RULE', 'MAX_IMPLS_PER_SLOT'):
    has(sym, 'model_const_' + sym, models)
has('translate_phase(', 'model_reuses_100_phase_machine', models)
has('disperse_suspects(', 'model_reuses_100_dispersion', models)
has('m.priority > cur.priority', 'model_priority_resolution', models)
has('"translation": Value::Null', 'model_never_invents_translation', models)
has('"state": PENDING_MODEL', 'model_pending_state', models)

# --- 8. unified runtime ----------------------------------------------------
rt = sources['runtime.rs']
for fn in ('pub fn new(', 'pub fn bind(', 'pub fn grant(', 'pub fn global_deny(',
           'pub fn depends_on(', 'pub fn ready(', 'pub fn invoke(',
           'pub fn read_shared(', 'pub fn dump(', 'pub fn unload('):
    has(fn, 'runtime_fn_' + fn, rt)
for fn in ('pub fn expose(', 'pub fn ask(', 'pub fn invoke(', 'pub fn send(',
           'pub fn reply(', 'pub fn deny(', 'pub fn set_alias(',
           'pub fn own_set(', 'pub fn publish_key(', 'pub fn cover_window(',
           'pub fn cover_seed(', 'pub fn i18n_register(', 'pub fn t(',
           'pub fn register_model(', 'pub fn model(', 'pub fn subscribe(',
           'pub fn broadcast(', 'pub fn depends_on(', 'pub fn ready(', 'pub fn dump('):
    has(fn, 'ctx_fn_' + fn, rt)
has('self.bus.is_blocked(', 'runtime_blacklist_gate', rt)
has('self.bus.take(', 'runtime_quota_gate', rt)
has('MODEL_SLOTS.contains(&id)', 'runtime_model_slot_route', rt)
has('HOST_PREFIX', 'runtime_host_route', rt)
has('self.host.revoke_all(plugin)', 'runtime_unload_revokes_grants', rt)
has('api_envelope(', 'runtime_unified_envelope', rt)

# --- 9. CLI ----------------------------------------------------------------
cli = sources['cli.rs']
for cmd in ('help', 'list-apis', 'probe', 'call', 'call-host', 'grant', 'send',
            'broadcast', 'subscribe', 'poll', 'blacklist', 'alias', 'own',
            'window', 'i18n', 'model', 'depends', 'ready', 'unload', 'dump'):
    has('"' + cmd + '"', 'cli_command_' + cmd, cli)
has('pub fn run(', 'cli_run_fn', cli)
has('CLI_SENDER', 'cli_identity', cli)
if not BIN.is_file():
    fail('cli_bin_missing')
bt = BIN.read_text(encoding='utf-8')
has('kcu_core::plugins::cli::run', 'bin_uses_cli_dispatch', bt)
has('std::process::exit(2)', 'bin_error_exit', bt)
if not TEST.is_file():
    fail('integration_test_missing')
it = TEST.read_text(encoding='utf-8')
for needle in ('PluginRuntime::new', '.expose(', '.send(', '.reply(', '.deny(',
               '.own_set(', '.publish_key(', '.cover_window(', '.i18n_register(',
               '.register_model(', '.call_host(', 'cli::run'):
    has(needle, 'integration_' + needle, it)

# --- 10. no new crates, no forbidden literals -------------------------------
cargo = CARGO.read_text(encoding='utf-8')
for banned in ('extism', 'wasmtime', 'abi_stable', 'inventory =', 'linkme', 'nylon-ring'):
    if banned in cargo:
        fail('new_third_party_crate ' + banned)
for used in ('uuid', 'semver', 'serde_json', 'libloading', 'ed25519-compact', 'hex'):
    if used not in cargo:
        fail('vendored_crate_missing ' + used)

PANIC = [r'\.expect\(', r'\bpanic!\(', r'\btodo!\(', r'\bunimplemented!\(',
         r'\.lock\(\)\.unwrap\(\)', r'\bunreachable!\(']
for name, text in sources.items():
    body = text.split('#[cfg(test)]')[0]
    if CN.search(body):
        fail('cn_literal_in_src ' + name)
    if re.search(r'https?://', body):
        fail('url_literal_in_src ' + name)
    if 'gh' + 'p_' in body:
        fail('credential_literal_in_src ' + name)
    for pat in PANIC:
        if re.search(pat, body):
            fail('panic_construct ' + name + ' ' + pat)

tests = sum(len(re.findall(r'^\s*#\[test\]', t, re.M)) for t in sources.values())
if tests < 45:
    fail('too_few_unit_tests %d' % tests)

ci = CI.read_text(encoding='utf-8')
if 'name: plugin_runtime_guard' not in ci or 'python3 scripts/plugin_runtime_guard.py' not in ci:
    fail('ci_step_missing')

print('PLUGIN_RUNTIME_GUARD_OK modules=9 bin=1 cli_commands=20 '
      'bus blacklist alias quota audit | own_registry shared_view | window_overlay z_order | '
      'i18n fallback_chain | host_apis=5 grant_gated | model_slots=2 pending_no_fake | '
      'runtime unified | v1_untouched license_verbatim zero_new_crate unit_tests=%d' % tests)
