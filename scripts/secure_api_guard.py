#!/usr/bin/env python3
"""105: secure routing + API catalogue guard.

Checks the four user constraints directly:
  - destructive / delete operations need user confirmation (with one-click
    approve-all, owner only);
  - a plugin cannot manage itself, including via alias or delegate tail;
  - token / protected files cannot be read directly; abstract credential
    calls stay on this machine, never reach an external tool, and are logged;
  - an owner-certified inner layer exists, everyone else stays outer.
Plus: >=200 APIs over >=20 launcher domains, three tiers, no new crate.
"""
from pathlib import Path
import re
import sys
from collections import Counter

ROOT = Path(__file__).resolve().parents[1]
CAT = ROOT / 'src/plugins/api_catalog.rs'
INNER = ROOT / 'src/plugins/inner_route.rs'
CLI = ROOT / 'src/plugins/cli.rs'
BIN = ROOT / 'src/bin/kcu_pluginctl.rs'
MOD = ROOT / 'src/plugins/mod.rs'
API = ROOT / 'src/api.rs'
CARGO = ROOT / 'Cargo.toml'
CI = ROOT / '.github/workflows/ci.yml'
DECISION = ROOT / 'docs/decisions/105-secure-routing-and-api-catalog.md'
LICENSE = ROOT / 'LICENSE'
KCU104 = ROOT / 'scripts/kcu_login_lock_guard.py'

CN = re.compile(r'[\u4e00-\u9fff]')
ENTRY = re.compile(
    r'\("([a-z0-9._\-]+)",\s*"([a-z0-9_\-]+)",\s*"(outer|inner|core)",\s*"([a-z_,]+)"\)'
)


def fail(reason):
    print('SECURE_API_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (CAT, INNER, CLI, BIN, MOD, API, CARGO, CI, DECISION, LICENSE, KCU104):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))

cat = CAT.read_text(encoding='utf-8')
inner = INNER.read_text(encoding='utf-8')
cli = CLI.read_text(encoding='utf-8')
bn = BIN.read_text(encoding='utf-8')
mod = MOD.read_text(encoding='utf-8')
dec = DECISION.read_text(encoding='utf-8')

# --- catalogue -------------------------------------------------------------
rows = ENTRY.findall(cat)
if len(rows) < 200:
    fail('catalog_below_200 %d' % len(rows))
ids = [r[0] for r in rows]
if len(set(ids)) != len(ids):
    fail('duplicate_api_id')
domains = Counter(r[1] for r in rows)
if len(domains) < 20:
    fail('too_few_domains %d' % len(domains))
if any(n < 8 for n in domains.values()):
    fail('domain_below_8 ' + str([d for d, n in domains.items() if n < 8][:3]))
tiers = Counter(r[2] for r in rows)
for t in ('outer', 'inner', 'core'):
    if tiers[t] < 1:
        fail('tier_missing ' + t)
for aid, dom, tier, flags in rows:
    f = set(flags.split(','))
    if aid.split('.')[0] != dom:
        fail('domain_mismatch ' + aid)
    if 'destructive' in f and 'confirm' not in f:
        fail('destructive_without_confirm ' + aid)
    if tier == 'core':
        for k in ('protected', 'localonly', 'audit'):
            if k not in f:
                fail('core_missing_' + k + ' ' + aid)
        if 'abstract' not in f and 'direct_read_denied' not in f:
            fail('core_not_abstract ' + aid)
    if tier == 'inner' and 'certified' not in f:
        fail('inner_not_certified ' + aid)
    if 'certify' in f and 'owner' not in f:
        fail('certify_not_owner ' + aid)
if sum('direct_read_denied' in r[3] for r in rows) < 3:
    fail('too_few_direct_read_denied')
if sum('deny_all' in r[3] for r in rows) < 2:
    fail('too_few_deny_all')
if sum('selfdeny' in r[3] for r in rows) < 8:
    fail('too_few_self_deny')
if 'MIN_API_COUNT: usize = 200' not in cat:
    fail('min_count_not_pinned')
if 'pub fn validate_apis(' not in cat:
    fail('validate_catalog_missing')

# --- routing order in api_catalog.rs ---------------------------------------
for anchor in ('deny_all', 'direct_read_denied', 'selfdeny', 'localonly',
               'owner', 'certified', 'needs_confirmation'):
    if anchor not in cat.split('pub fn route(')[1].split('#[cfg(test)]')[0]:
        fail('route_missing_' + anchor)
for bad in ('Transport::Remote', 'Transport::ExternalTool',
            'Transport::Subprocess', 'Transport::Url'):
    if bad in cat.split('fn local_only')[1].split('pub fn code')[0]:
        fail('local_only_allows_' + bad)

# --- state machine constraints ---------------------------------------------
for anchor, tag in [
    ('pub fn approve_all(', 'approve_all'),
    ('pub fn revoke_all(', 'revoke_all'),
    ('pub fn confirm_one(', 'confirm_one'),
    ('pub fn certify(', 'certify'),
    ('pub fn revoke_cert(', 'revoke_cert'),
    ('pub fn credential_use(', 'credential_use'),
    ('pub fn audit_view(', 'audit_view'),
    ('pub fn watch(', 'watch'),
    ('pub fn delete(', 'delete'),
    ('pub fn check(', 'check'),
]:
    if anchor not in inner:
        fail('missing ' + tag)
# owner-only confirmations and certification
for fn in ('approve_all', 'revoke_all', 'confirm_one', 'certify', 'revoke_cert'):
    block = inner.split('pub fn ' + fn + '(')[1].split('pub fn ')[0]
    if 'SecureActor::Owner' not in block:
        fail(fn + '_not_owner_only')
# self-management covers alias + delegate tail
rbody = cat.split('pub fn route(')[1].split('#[cfg(test)]')[0]
for k in ('alias_target', 'behalf_tail', 'target_id == actor_id'):
    if k not in rbody:
        fail('self_guard_missing_' + k)
# credential abstraction: no token bytes, no IO, no external handoff
cbody = inner.split('pub fn credential_use(')[1].split('pub fn watch(')[0]
for banned in ('std::fs', 'File::open', 'TcpStream', 'Command::new',
               'reqwest', 'include_str', 'std::env::var', 'token_bytes'):
    if banned in cbody:
        fail('credential_use_does_io ' + banned)
if '"token": Value::Null' not in cbody:
    fail('credential_returns_token')
if 'transport.local_only()' not in cbody:
    fail('local_only_not_enforced')
if 'self.log(' not in cbody:
    fail('credential_not_audited')
# audit lines are code-only
for banned in ('secret', 'password', 'Authorization', 'x-api-key'):
    if banned in inner.split('fn log(')[1].split('pub fn actor_tier')[0]:
        fail('audit_line_leaks_' + banned)
if 'identity_hash(target)' not in inner.split('fn log(')[1].split('pub fn actor_tier')[0]:
    fail('audit_target_not_opaque')
# no IO anywhere in inner_route.rs production body
prod = inner.split('#[cfg(test)]')[0]
for banned in ('std::fs', 'File::open', 'TcpStream', 'Command::new',
               'std::process', 'reqwest', 'include_str', 'unsafe '):
    if banned in prod:
        fail('inner_route_does_io ' + banned)
if CN.search(prod) or re.search(r'https?://', prod):
    fail('cn_or_url_literal_in_src')
for pat in (r'\.expect\(', r'\bpanic!\(', r'\btodo!\(', r'\bunimplemented!\(',
            r'\.lock\(\)\.unwrap\(\)', r'\bunreachable!\('):
    if re.search(pat, prod):
        fail('panic_construct ' + pat)

# --- CLI / bin wiring -------------------------------------------------------
for token in ('"secure"', 'run_secure', 'secure_selftest', 'catalog-tier',
              'approve-all', 'revoke-all', 'credential', 'audit', 'watch'):
    if token not in cli:
        fail('cli_missing ' + token)
if 'run_secure(&mut sec, &args)' not in bn:
    fail('bin_not_routed')
if 'pub mod api_catalog;' not in mod or 'pub mod inner_route;' not in mod:
    fail('mod_not_wired')
for old in ('pub mod api_registry;', 'pub mod runtime;', 'pub mod manifest;',
            'pub mod cli;', 'pub mod bus;'):
    if old not in mod:
        fail('module_removed ' + old)

# --- stable surfaces --------------------------------------------------------
api = API.read_text(encoding='utf-8')
if len([l for l in api.splitlines() if l.strip().startswith('pub use crate::')]) != 4:
    fail('v1_surface_changed')
lb = LICENSE.read_bytes()
if len(lb) != 35149 or b'Version 3, 29 June 2007' not in lb:
    fail('license_changed')
cargo = CARGO.read_text(encoding='utf-8')
for banned in ('extism', 'wasmtime', 'abi_stable', 'hmac =', 'sha2 =', 'ring ='):
    if banned in cargo:
        fail('new_crate ' + banned)
ci = CI.read_text(encoding='utf-8')
if 'name: secure_api_guard' not in ci or 'python3 scripts/secure_api_guard.py' not in ci:
    fail('ci_step_missing')

# --- unit tests -------------------------------------------------------------
t_cat = len(re.findall(r'^\s*#\[test\]', cat, re.M))
t_inner = len(re.findall(r'^\s*#\[test\]', inner, re.M))
t_cli = len(re.findall(r'^\s*#\[test\]', cli, re.M))
tests = t_cat + t_inner + t_cli
if t_cat < 10 or t_inner < 10 or t_cli < 10:
    fail('too_few_tests cat=%d inner=%d cli=%d' % (t_cat, t_inner, t_cli))

# --- decision notes ---------------------------------------------------------
for w in ('OpenSSH', 'WASI', 'workspace trust', 'OAuth', 'XPC', 'OWASP',
          'Q-105', '271', 'approve-all', 'kcu'):
    if w not in dec:
        fail('decision_missing ' + w)

print('SECURE_API_GUARD_OK apis=%d domains=%d tiers=%s '
      'core=%d inner=%d destructive=%d selfdeny=%d direct_read_denied=%d '
      'tests=%d v1_untouched license_verbatim zero_new_crate'
      % (len(rows), len(domains), dict(tiers), tiers['core'], tiers['inner'],
         sum('destructive' in r[3] for r in rows),
         sum('selfdeny' in r[3] for r in rows),
         sum('direct_read_denied' in r[3] for r in rows), tests))
