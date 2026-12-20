#!/usr/bin/env python3
"""106: API contract docs + unified invoke pipeline guard.

Checks:
  - every catalogue API has exactly one doc row and vice versa;
  - the generated reference covers every id and states the real counts;
  - the invoke pipeline exposes gate/pending/approve/handler entry points;
  - the CLI exposes api / invoke / pending / approve subcommands;
  - the CI step exists and no dependency was added.
"""
from pathlib import Path
import re
import sys
from collections import Counter

ROOT = Path(__file__).resolve().parents[1]
CAT = ROOT / 'src/plugins/api_catalog.rs'
DOCS = ROOT / 'src/plugins/api_docs.rs'
INVOKE = ROOT / 'src/plugins/api_invoke.rs'
INNER = ROOT / 'src/plugins/inner_route.rs'
CLI = ROOT / 'src/plugins/cli.rs'
MOD = ROOT / 'src/plugins/mod.rs'
REF = ROOT / 'docs/api/api-reference.md'
GEN = ROOT / 'scripts/api_reference.py'
CI = ROOT / '.github/workflows/ci.yml'
DECISION = ROOT / 'docs/decisions/106-api-completion.md'
CARGO = ROOT / 'Cargo.toml'

ENTRY = re.compile(
    r'\("([a-z0-9._\-]+)",\s*"([a-z0-9_\-]+)",\s*"(outer|inner|core)",\s*"([a-z_,]+)"\)'
)
DOC = re.compile(
    r'\("([a-z0-9._\-]+)",\s*"([^"]*)",\s*"([^"]*)",\s*"([^"]*)"\)'
)
REGISTER = re.compile(r'r\.register\("([a-z0-9._\-]+)",\s*([a-z0-9_]+)\)')


def fail(reason):
    print('API_DOCS_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (CAT, DOCS, INVOKE, INNER, CLI, MOD, REF, GEN, CI, DECISION, CARGO):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))

cat = CAT.read_text(encoding='utf-8')
docs_text = DOCS.read_text(encoding='utf-8')
invoke = INVOKE.read_text(encoding='utf-8')
inner = INNER.read_text(encoding='utf-8')
cli = CLI.read_text(encoding='utf-8')
mod = MOD.read_text(encoding='utf-8')
ref = REF.read_text(encoding='utf-8')
ci = CI.read_text(encoding='utf-8')

rows = ENTRY.findall(cat)
if len(rows) < 300:
    fail('catalog_below_300 %d' % len(rows))
ids = [r[0] for r in rows]
if len(set(ids)) != len(ids):
    fail('duplicate_api_id')
domains = Counter(r[1] for r in rows)
if len(domains) < 40:
    fail('domains_below_40 %d' % len(domains))
if any(n < 8 for n in domains.values()):
    fail('domain_below_8 ' + str([d for d, n in domains.items() if n < 8][:3]))

doc_rows = DOC.findall(docs_text)
doc_ids = [d[0] for d in doc_rows]
if len(set(doc_ids)) != len(doc_ids):
    fail('duplicate_doc_id')
if set(doc_ids) != set(ids):
    missing = sorted(set(ids) - set(doc_ids))[:3]
    extra = sorted(set(doc_ids) - set(ids))[:3]
    fail('doc_mismatch missing=%s extra=%s' % (missing, extra))
for did, summary, params, returns in doc_rows:
    if not (summary.strip() and params.strip() and returns.strip()):
        fail('empty_doc_field ' + did)
if 'pub fn validate_docs(' not in docs_text:
    fail('validate_docs_missing')
if 'pub fn describe(' not in docs_text:
    fail('describe_missing')

# generated reference covers every id and the real totals
for aid in ids:
    if '`%s`' % aid not in ref:
        fail('reference_missing_' + aid)
if '| API 总数 | %d |' % len(rows) not in ref:
    fail('reference_total_mismatch')
if '| 功能域 | %d |' % len(domains) not in ref:
    fail('reference_domain_mismatch')

# invoke pipeline surface
for anchor in ('pub fn builtin(', 'pub fn dispatch(', 'pub fn register(',
               'pub fn params_within_budget(', 'pub fn handler(', 'pub fn ids('):
    if anchor not in invoke:
        fail('invoke_missing_' + anchor)
handlers = REGISTER.findall(invoke.split('#[cfg(test)]')[0])
if len(handlers) < 10:
    fail('builtin_handlers_below_10 %d' % len(handlers))
for hid, _fn in handlers:
    if hid not in set(ids):
        fail('handler_outside_catalog ' + hid)
for anchor in ('pub fn invoke(', 'pub fn invoke_with(', 'pub fn pending_list(',
               'pub fn approve_pending(', 'pub fn pending_confirmations(',
               'pub struct PendingConfirmation', 'UnknownPending'):
    if anchor not in inner:
        fail('inner_missing_' + anchor)
for token in ('"api"', '"invoke"', '"pending"', '"approve"'):
    if token not in cli:
        fail('cli_missing_' + token)
if 'pub mod api_docs;' not in mod or 'pub mod api_invoke;' not in mod:
    fail('mod_not_wired')
if 'name: api_docs_guard' not in ci or 'python3 scripts/api_docs_guard.py' not in ci:
    fail('ci_step_missing')
for banned in ('extism', 'wasmtime', 'abi_stable'):
    if banned in CARGO.read_text(encoding='utf-8'):
        fail('new_crate_' + banned)

print('API_DOCS_GUARD_OK apis=%d domains=%d docs=%d handlers=%d ref_lines=%d'
      % (len(rows), len(domains), len(doc_rows), len(handlers), len(ref.splitlines())))
