#!/usr/bin/env python3
"""104: login page replacement lock + KCU naming preservation guard.

Two jobs:
  1. the built-in login page is pinned and every replacement is fail-closed
     unless an owner-key proof is verified against compile-time anchors;
  2. every KCU-prefixed name that existed at the end of round 103 is still
     present. New names may be added; existing ones may not be renamed or
     deleted.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/lightweight/kcu_login_lock.rs'
MOD = ROOT / 'src/lightweight/mod.rs'
CLI = ROOT / 'src/plugins/cli.rs'
API = ROOT / 'src/api.rs'
CARGO = ROOT / 'Cargo.toml'
CI = ROOT / '.github/workflows/ci.yml'
DECISION = ROOT / 'docs/decisions/104-login-page-lock.md'
LICENSE = ROOT / 'LICENSE'
LOGIN = ROOT / 'src/lightweight/login.rs'

NAME_RE = re.compile(
    r'\bKCU[_-][A-Za-z0-9_-]+|\bkcu[_-][A-Za-z0-9_-]+|\bkcu[A-Z][A-Za-z0-9_]+'
)
CN = re.compile(r'[\u4e00-\u9fff]')

# Frozen at round 103 (commit 304a541). Addition is allowed, removal is not.
KCU_NAME_BASELINE = [
    'KCU-7F3A', 'KCU-Launcher', 'KCU-Launcher-Desktop', 'KCU-Launcher-LICENSE',
    'KCU-Migrator', 'KCU-Studios', 'KCU-launcher-for-pc', 'KCU-launcher-special',
    'KCU_BACKEND_BASE', 'KCU_CF_API_KEY', 'KCU_CHROME', 'KCU_DOWNLOAD_REGION',
    'KCU_LANG', 'KCU_LANG_PACK_BASE', 'KCU_MAX_ITER', 'KCU_MIRROR_BASE',
    'KCU_NAMESPACE', 'KCU_PAT', 'KCU_TEST_ROOT',
    'kcu-00000001', 'kcu-0000000f', 'kcu-00000010', 'kcu-abi-', 'kcu-cargo-',
    'kcu-ci', 'kcu-core', 'kcu-fixture-0001', 'kcu-fixture-0002', 'kcu-launcher',
    'kcu-launcher-desktop', 'kcu-launcher-verifier', 'kcu-lifecycle-',
    'kcu-paper', 'kcu-plugin', 'kcu-plugin-1', 'kcu-rustup-init', 'kcu-v2',
    'kcu-verifier', 'kcuBound', 'kcu_alpha', 'kcu_api_',
    'kcu_api_plugin_p1_one', 'kcu_bare', 'kcu_core', 'kcu_fixture_', 'kcu_hex',
    'kcu_lifecycle_', 'kcu_mod_download_', 'kcu_pat', 'kcu_plugin_abi_major',
    'kcu_plugin_abi_minor', 'kcu_plugin_init', 'kcu_plugin_shutdown',
    'kcu_pluginctl', 'kcu_recorder', 'kcu_robust_048',
]

SKIP_SUFFIX = {'.png', '.jpg', '.jpeg', '.gif', '.ico', '.zip', '.wasm', '.pdf'}


def fail(reason):
    print('KCU_LOGIN_LOCK_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, MOD, CLI, API, CARGO, CI, DECISION, LICENSE, LOGIN):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))

s = SRC.read_text(encoding='utf-8')
mod = MOD.read_text(encoding='utf-8')
cli = CLI.read_text(encoding='utf-8')
dec = DECISION.read_text(encoding='utf-8')


def has(needle, tag, text=None):
    if needle not in (text if text is not None else s):
        fail('missing ' + tag)


# --- wiring ----------------------------------------------------------------
has('pub mod kcu_login_lock;', 'mod_declare', mod)
for sym in ('KcuLoginGuard', 'KcuLoginProof', 'KcuLoginDecision',
            'kcu_login_digest', 'kcu_login_fingerprint', 'kcu_login_hmac_tag',
            'kcu_login_signature', 'KCU_LOGIN_PAGE_V1', 'KCU_LOGIN_DIGEST_V1'):
    has(sym, 'reexport_' + sym, mod)
has('"login-lock"', 'cli_command', cli)
has('login_lock_cli_status_verify_fields_selftest', 'cli_test', cli)
for op in ('"status"', '"verify"', '"selftest"', '"fields"'):
    has(op, 'cli_op_' + op.strip('"'), cli)
if 'name: kcu_login_lock_guard' not in CI.read_text(encoding='utf-8'):
    fail('ci_step_missing')

# --- fail-closed lock ------------------------------------------------------
for anchor, tag in [
    ('pub fn verify_page(', 'verify_page'),
    ('pub fn replace_page(', 'replace_page'),
    ('pub fn kcu_login_digest(', 'digest'),
    ('fn kcu_login_hmac(', 'hmac'),
    ('pub fn kcu_login_fingerprint(', 'fingerprint'),
    ('pub fn kcu_login_signature(', 'ed25519_sign'),
    ('fn ct_eq(', 'constant_time_eq'),
    ('pub fn status(', 'status'),
    ('pub fn contract_snapshot(', 'contract_snapshot'),
]:
    has(anchor, tag)
for c in ('KCU_LOGIN_PAGE_ID', 'KCU_LOGIN_PAGE_V1', 'KCU_LOGIN_DIGEST_V1',
          'KCU_LOGIN_KEY_ENV', 'KCU_LOGIN_TRUSTED_FINGERPRINT',
          'KCU_LOGIN_TRUSTED_PUBLIC_KEY', 'KCU_LOGIN_TAG_BYTES',
          'KCU_LOGIN_MAX_PAGE_BYTES'):
    has('pub const ' + c, 'const_' + c)
if 'pub const KCU_LOGIN_TRUSTED_FINGERPRINT: [u8; 32] = [0u8; 32];' not in s:
    fail('fingerprint_must_stay_placeholder')
if 'pub const KCU_LOGIN_TRUSTED_PUBLIC_KEY: [u8; 32] = [0u8; 32];' not in s:
    fail('public_key_must_stay_placeholder')
for d in ('allowed_builtin', 'allowed_with_key', 'denied_no_proof',
          'denied_key_mismatch', 'denied_bad_tag', 'denied_bad_signature',
          'denied_invalid_page', 'denied_unconfigured'):
    has('"' + d + '"', 'decision_' + d)
has('replace_denied_without_owner_key', 'policy_string')
has('compile_time_anchor_no_env_override', 'anchor_rule')
has('"[KCU] lightweight login-lock {}', 'audit_prefix')
if 'std::env::var' in s or 'env::var_os' in s:
    fail('env_var_must_not_override_compiled_anchor')
if 'verify_detached(&pk, page, &sig)' not in s:
    fail('ed25519_verify_not_reused')
if 'digest == self.active_digest' not in s:
    fail('builtin_pin_check_missing')
if 'if !self.configured()' not in s:
    fail('unconfigured_deny_missing')

# --- source hygiene --------------------------------------------------------
body = s.split('#[cfg(test)]')[0]
if CN.search(body):
    fail('cn_literal_in_src')
if re.search(r'https?://', body):
    fail('url_literal_in_src')
if 'gh' + 'p_' in body or 'x-api-key' in body.lower() or 'C:\\\\' in body:
    fail('credential_literal_in_src')
for pat in (r'\.expect\(', r'\bpanic!\(', r'\btodo!\(', r'\bunimplemented!\(',
            r'\.lock\(\)\.unwrap\(\)', r'\bunreachable!\('):
    if re.search(pat, body):
        fail('panic_construct ' + pat)
tests = len(re.findall(r'^\s*#\[test\]', s, re.M))
if tests < 11:
    fail('too_few_unit_tests %d' % tests)
for ref in ('b23c33ae8ad87816bbb416d1b54e8ff80d7af9d62bf2e95c619b7e28b91619e9',
            '3d94eea49c580aef816935762be049559d6d1440dede12e6a125f1841fff8e6f',
            '0fe5fd97bcb02ec88d15dcc88a4743533c5ac9df8538efe2765e8679387df765'):
    if ref not in s:
        fail('independent_reference_missing')

# --- stable surfaces untouched --------------------------------------------
api = API.read_text(encoding='utf-8')
if len([l for l in api.splitlines() if l.strip().startswith('pub use crate::')]) != 4:
    fail('v1_surface_changed')
lb = LICENSE.read_bytes()
if len(lb) != 35149 or b'Version 3, 29 June 2007' not in lb:
    fail('license_changed')
cargo = CARGO.read_text(encoding='utf-8')
if 'name = "kcu-core"' not in cargo or 'name = "kcu_core"' not in cargo:
    fail('kcu_crate_name_changed')
for banned in ('hmac =', 'sha2 =', 'ring =', 'aes-gcm', 'wasmtime'):
    if banned in cargo:
        fail('new_crate ' + banned)
for old in ('pub mod api_registry;', 'pub mod runtime;', 'pub mod manifest;',
            'pub mod bus;', 'pub mod cli;'):
    has(old, 'module_kept_' + old, (ROOT / 'src/plugins/mod.rs').read_text(encoding='utf-8'))
if 'pub mod login;' not in mod or 'pub mod kcu_login_lock;' not in mod:
    fail('login_modules_missing')
if 'AuthKind' not in LOGIN.read_text(encoding='utf-8'):
    fail('original_login_module_changed')

# --- KCU naming baseline ---------------------------------------------------
texts = []
for p in ROOT.rglob('*'):
    if not p.is_file() or p.suffix in SKIP_SUFFIX:
        continue
    rel = str(p.relative_to(ROOT))
    if rel.startswith('.git/') or rel.startswith('target/'):
        continue
    try:
        texts.append(p.read_text(encoding='utf-8', errors='ignore'))
    except OSError:
        continue
current = set()
for t in texts:
    for m in NAME_RE.finditer(t):
        current.add(m.group(0))
missing = [n for n in KCU_NAME_BASELINE if n not in current]
if missing:
    fail('kcu_names_removed ' + ','.join(missing[:6]))
for must in ('kcu_pluginctl', 'kcu_plugin_init', 'kcu_plugin_shutdown',
             'KCU_PAT', 'KCU_LANG', 'kcu-core', 'kcu_core'):
    if must not in current:
        fail('key_kcu_name_missing ' + must)
all_text = ''.join(texts)
for fresh in ('KcuLoginGuard', 'KcuLoginProof', 'KCU_LOGIN_PAGE_V1',
              'kcu_login_digest', 'kcu_login_hmac_tag'):
    if fresh not in all_text:
        fail('new_kcu_name_missing ' + fresh)
if '[KCU] ' not in all_text:
    fail('kcu_log_prefix_removed')

# --- decision file notes ---------------------------------------------------
for word in ('symmetric', 'Ed25519', 'placeholder', 'Q-104-01', 'kcu'):
    if word not in dec:
        fail('decision_missing ' + word)

print('KCU_LOGIN_LOCK_GUARD_OK lock=fail_closed anchors=placeholder '
      'kcu_names_kept=%d new_kcu_names=5 unit_tests=%d v1_untouched license_verbatim'
      % (len(KCU_NAME_BASELINE), tests))
