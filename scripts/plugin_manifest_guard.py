#!/usr/bin/env python3
"""103: package / ABI / model-contract draft guard.

Structural anchors only: the draft data layer must stay pure (no loading,
no init, no execution), the 102 runtime and the api::v1 surface must be
untouched, and every shape must be traceable to the reference contracts the
decision file lists.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/plugins/manifest.rs'
MOD = ROOT / 'src/plugins/mod.rs'
CLI = ROOT / 'src/plugins/cli.rs'
API = ROOT / 'src/api.rs'
CARGO = ROOT / 'Cargo.toml'
CI = ROOT / '.github/workflows/ci.yml'
DECISION = ROOT / 'docs/decisions/103-api-reference-research.md'
LICENSE = ROOT / 'LICENSE'
CN = re.compile(r'[\u4e00-\u9fff]')


def fail(reason):
    print('PLUGIN_MANIFEST_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, MOD, CLI, API, CARGO, CI, DECISION, LICENSE):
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
has('pub mod manifest;', 'mod_declare', mod)
for sym in ('parse_manifest', 'abi_negotiate', 'pending_translate', 'pending_rank',
            'contract_snapshot', 'PluginManifest', 'AbiDescriptor', 'Negotiation'):
    has(sym, 'reexport_' + sym, mod)
for cmd in ('"manifest"', '"abi"', '"contract"'):
    has(cmd, 'cli_command_' + cmd.strip('"'), cli)
has('manifest_abi_and_contract_cli_commands', 'cli_test', cli)
for old in ('pub mod api_registry;', 'pub use api_registry::{',
            'pub mod runtime;', 'pub mod cli;', 'pub mod bus;'):
    has(old, '102_module_kept_' + old, mod)

# --- draft layer is pure ---------------------------------------------------
for banned in ('libloading::', 'Library::new', 'std::process::', 'Command::new',
               'unsafe ', 'extern "C"', 'dlsym', 'GetProcAddress'):
    if banned in s:
        fail('draft_layer_is_not_pure ' + banned)
has('does not load a library', 'pure_documented', s)

# --- reference-traceable shapes -------------------------------------------
for anchor, tag in [
    ('pub fn parse_manifest(', 'parse_manifest'),
    ('pub fn negotiate(', 'negotiate'),
    ('pub fn parse_abi_descriptor(', 'parse_abi_descriptor'),
    ('pub fn parse_translate_request(', 'parse_translate_request'),
    ('pub fn parse_rank_request(', 'parse_rank_request'),
    ('pub fn pending_translate(', 'pending_translate'),
    ('pub fn pending_rank(', 'pending_rank'),
    ('pub fn contract_snapshot(', 'contract_snapshot'),
    ('pub fn valid_reverse_domain_id(', 'valid_reverse_domain_id'),
]:
    has(anchor, tag)
for c in ('SCHEMA_VERSION', 'API_VERSION', 'ABI_VERSION', 'ABI_STRUCT_SIZE_V1',
          'ABI_STRUCT_SIZE_V2', 'ALLOWED_CAPABILITIES', 'MODEL_SLOT_IDS',
          'CONTRIBUTION_KINDS', 'LIMIT_KEYS'):
    has('pub const ' + c, 'const_' + c)
for e in ('BadSchemaVersion', 'BadApiVersion', 'BadDirBinding', 'GrantEscalation',
          'UnknownCapability', 'StructTooSmall', 'VersionMismatch'):
    has(e, 'error_' + e)
has('"pending_model"', 'pending_state')
has('"submitted_document_index"', 'rank_index_semantics')
has('"no_fabricated_translation"', 'no_fake_translation')
has('"text": Value::Null', 'null_translation')
has('"relevance_score": Value::Null', 'null_score')
has('semver::Version::parse(&version)', 'semver_version_check')
has('valid_sha256_hex', 'hash_check')

# --- stable surfaces untouched --------------------------------------------
api = API.read_text(encoding='utf-8')
if len([l for l in api.splitlines() if l.strip().startswith('pub use crate::')]) != 4:
    fail('v1_surface_changed')
lb = LICENSE.read_bytes()
if len(lb) != 35149 or b'Version 3, 29 June 2007' not in lb:
    fail('license_changed')
cargo = CARGO.read_text(encoding='utf-8')
for banned in ('extism', 'wasmtime', 'abi_stable', 'serde =', 'wit-bindgen'):
    if banned in cargo:
        fail('new_crate ' + banned)

# --- source hygiene --------------------------------------------------------
body = s.split('#[cfg(test)]')[0]
if CN.search(body):
    fail('cn_literal_in_src')
if re.search(r'https?://', body):
    fail('url_literal_in_src')
if 'gh' + 'p_' in body:
    fail('credential_literal_in_src')
for pat in (r'\.expect\(', r'\bpanic!\(', r'\btodo!\(', r'\bunimplemented!\(',
            r'\.lock\(\)\.unwrap\(\)', r'\bunreachable!\('):
    if re.search(pat, body):
        fail('panic_construct ' + pat)
tests = len(re.findall(r'^\s*#\[test\]', s, re.M))
if tests < 9:
    fail('too_few_unit_tests %d' % tests)

# --- decision file must cite references ------------------------------------
for ref in ('Extism', 'VS Code', 'abi_stable', 'Arcade', 'Hypaware', 'wasmnest',
            'DeepL', 'LibreTranslate', 'Cohere', 'cbSize'):
    if ref not in dec:
        fail('decision_missing_reference ' + ref)
if 'api::v1' not in dec:
    fail('decision_missing_v1_note')

ci = CI.read_text(encoding='utf-8')
if 'name: plugin_manifest_guard' not in ci or 'python3 scripts/plugin_manifest_guard.py' not in ci:
    fail('ci_step_missing')

print('PLUGIN_MANIFEST_GUARD_OK draft_layer=pure references=10 '
      'cli_commands=3 unit_tests=%d v1_untouched license_verbatim zero_new_crate' % tests)
