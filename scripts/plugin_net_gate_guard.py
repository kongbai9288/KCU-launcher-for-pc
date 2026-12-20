#!/usr/bin/env python3
"""105: plugin process isolation / launcher-owned egress gateway guard.

Structural anchors only. The module models the topology; it must not start a
process, bind a socket, install a firewall rule, or perform network IO. The
102/103/104 surfaces, the api::v1 contract, the GPL license and every
kcu-prefixed name stay intact.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/plugins/plugin_net_gate.rs'
MOD = ROOT / 'src/plugins/mod.rs'
CLI = ROOT / 'src/plugins/cli.rs'
API = ROOT / 'src/api.rs'
CARGO = ROOT / 'Cargo.toml'
CI = ROOT / '.github/workflows/ci.yml'
DECISION = ROOT / 'docs/decisions/105-plugin-process-isolation.md'
LICENSE = ROOT / 'LICENSE'
LOGIN_LOCK = ROOT / 'src/lightweight/kcu_login_lock.rs'

CN = re.compile(r'[\u4e00-\u9fff]')


def fail(reason):
    print('PLUGIN_NET_GATE_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, MOD, CLI, API, CARGO, CI, DECISION, LICENSE, LOGIN_LOCK):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))

s = SRC.read_text(encoding='utf-8')
mod = MOD.read_text(encoding='utf-8')
cli = CLI.read_text(encoding='utf-8')
ci = CI.read_text(encoding='utf-8')
dec = DECISION.read_text(encoding='utf-8')
body = s.split('#[cfg(test)]')[0]


def has(needle, tag, text=None):
    if needle not in (text if text is not None else s):
        fail('missing ' + tag)


# --- wiring ----------------------------------------------------------------
has('pub mod plugin_net_gate;', 'mod_declare', mod)
for sym in ('KcuNetGate', 'KcuEgressPolicy', 'KcuNetDecision', 'KcuNetRequest',
            'KcuNetResponse', 'KcuProcessRole', 'KcuFirewallRule', 'KcuIpcKind',
            'KcuUserDataScope', 'KcuNetIntent', 'parse_net_request',
            'KCU_NET_GATE_ID', 'KCU_NET_REQUEST_ENVELOPE', 'KCU_NET_RESPONSE_ENVELOPE'):
    has(sym, 'reexport_' + sym, mod)
for c in ('"net-gate"', '"authz"', '"deploy"', '"login-bridge"'):
    has(c, 'cli_command_' + c.strip('"'), cli)
has('net_gate_cli_status_policy_check_login_fields_selftest_response', 'cli_test', cli)
has('cli_106_authz_deploy_login_bridge_owner_decisions', 'cli_106_test', cli)
for op in ('"status"', '"policy"', '"check"', '"login"', '"fields"', '"selftest"', '"response"'):
    has(op, 'cli_op_' + op.strip('"'), cli)
if 'name: plugin_net_gate_guard' not in ci or 'python3 scripts/plugin_net_gate_guard.py' not in ci:
    fail('ci_step_missing')

# --- pure data layer: no process / socket / firewall / network IO ----------
# Documentation comments may name WFP / MSAL / PKCE as references; only code
# lines are checked for real calls.
code_lines = '\n'.join(l for l in body.splitlines() if not l.strip().startswith('//'))
for banned in ('std::net', 'TcpListener', 'TcpStream', 'UdpSocket', 'std::process',
               'Command::new', 'libloading', 'dlsym', 'GetProcAddress', 'WFP',
               'windows_sys', 'winapi', 'extern "C"', 'unsafe ', 'tokio', 'reqwest',
               'hyper', 'socket(', '.bind(', '.connect(', 'std::env::var',
               'UdpSocket::bind', 'std::fs::write'):
    if banned in code_lines:
        fail('not_pure_data_layer ' + banned)
has('does NOT start a process', 'purity_documented', body)
has('"process_started": false', 'no_process_flag')
has('"firewall_installed": false', 'no_firewall_flag')
has('"real_forwarding": false', 'no_forwarding_flag')

# --- fail-closed policy ----------------------------------------------------
for anchor, tag in [
    ('pub fn parse_net_request(', 'parse_request'),
    ('pub fn submit(', 'submit'),
    ('fn evaluate(', 'evaluate'),
    ('pub fn build_response(', 'build_response'),
    ('pub fn verify_response_origin(', 'verify_response'),
    ('pub fn firewall_plan(', 'firewall_plan'),
    ('pub fn login_surface_policy(', 'login_policy'),
    ('pub fn data_residency(', 'data_residency'),
    ('pub fn status(', 'status'),
    ('pub fn contract_snapshot(', 'contract_snapshot'),
]:
    has(anchor, tag)
has('pub const KCU_NET_SOLE_EGRESS', 'sole_egress_const')
has('pub const KCU_NET_REQUEST_ENVELOPE', 'request_envelope_const')
has('pub const KCU_NET_RESPONSE_ENVELOPE', 'response_envelope_const')
has('use crate::lightweight::kcu_login_lock::KCU_LOGIN_DIGEST_V1;', 'login_lock_link')
for c in ('KCU_NET_MAX_REQUEST_BYTES', 'KCU_NET_MAX_RESPONSE_BYTES',
          'KCU_NET_RATE_PER_WINDOW', 'KCU_NET_ALLOWED_METHODS'):
    has('pub const ' + c, 'const_' + c)
if 'deny_all: true,' not in s or 'owner_approved: false,' not in s or 'user_approved: false,' not in s:
    fail('default_not_deny_all')
for d in ('forwarded', 'denied_forged_origin', 'denied_phishing_surface',
          'denied_credential_scope', 'denied_user_consent_missing',
          'denied_egress_blocked', 'denied_host_not_allowlisted',
          'denied_insecure_scheme', 'denied_oversize',
          'denied_capability_missing', 'denied_rate_limited'):
    has('"' + d + '"', 'decision_' + d)
has('"plugin_no_direct_socket_launcher_forwards_and_returns"', 'topology_rule')
has('"microsoft_login_owner"', 'login_owner_field')
has('"denied_phishing_surface"', 'phishing_deny')
has('"system_browser_pkce": "launcher_only"', 'pkce_launcher_only')
has('"loopback_listener_owner"', 'loopback_owner')
has('"holder": "user_launcher"', 'data_holder')
has('"credential": "never"', 'credential_never')
has('stripped: true,', 'response_stripped')
has('resp.origin == KCU_NET_ORIGIN_LAUNCHER', 'response_origin_check')
# 106 owner decisions
for a,tag in [
    ('pub const KCU_AUTHZ_NORMAL_DEFAULT_GRANTED', 'normal_default_const'),
    ('pub const KCU_HIGH_RISK_CAPABILITIES', 'high_risk_list'),
    ('pub const KCU_FORBIDDEN_CAPABILITY_PREFIXES', 'forbidden_prefixes'),
    ('pub struct KcuGrantGate', 'grant_gate'),
    ('pub fn confirm_hard_prompt(', 'hard_prompt_confirm'),
    ('pub struct KcuDeploymentProfile', 'deploy_profile'),
    ('pub fn options() -> Value', 'deploy_options'),
    ('pub struct KcuLoginBridge', 'login_bridge'),
    ('pub fn kcu_sha256(', 'sha256'),
    ('pub fn begin(&self, seed: &[u8; 32])', 'pkce_begin'),
    ('pub fn authorize_url(', 'authorize_url'),
    ('pub fn complete(&self, pair:', 'pkce_complete'),
    ('pub fn owner_policy(', 'owner_policy'),
    ('let grant = self.authz.authorize(', 'authz_used_in_gate'),
    ('grant != KcuGrantDecision::GrantedAfterHardPrompt', 'hard_prompt_outranks_grants'),
    ('"granted_normal"', 'code_granted_normal'),
    ('"hard_prompt_required"', 'code_hard_prompt_required'),
    ('"granted_after_hard_prompt"', 'code_granted_after_hard_prompt'),
    ('"denied_forbidden"', 'code_denied_forbidden'),
    ('"pending_hard_prompt"', 'code_pending_hard_prompt'),
    ('"denied_forbidden_capability"', 'code_denied_forbidden_capability'),
    ('"normal_default": "all_granted"', 'policy_normal_all_granted'),
    ('"high_risk": "hard_prompt_required_non_skippable"', 'policy_high_risk_hard'),
    ('"credential": "never"', 'policy_credential_never'),
    ('"login_page_replace": "104_owner_key_only"', 'policy_104_lock'),
    ('"all_selectable": true', 'deploy_all_selectable'),
    ('"hard_pinned": false', 'deploy_not_hard_pinned'),
    ('"connected": true', 'bridge_connected'),
    ('"mode": "system_browser_pkce_loopback"', 'bridge_mode'),
    ('"loopback_port": "host_supplied_dynamic_not_hardpinned"', 'no_hardpinned_port'),
    ('"launch_system_browser": "unstarted"', 'host_hook_unstarted'),
    ('"plugin_can_own_any_of_these": false', 'plugin_cannot_own_login'),
    ('"models": "pending_model_real_models_not_supplied"', 'models_not_given'),
    ('"egress_still_denied_by_default"', 'egress_still_denied'),
    ('"high_risk_hard_prompt", "credential_never"', 'defaults_106'),
]:
    has(a, tag)
has('r.intent != KcuNetIntent::Network', 'intent_gate')
has('r.scope == KcuUserDataScope::Credential', 'credential_gate')
has('r.origin_role != KcuProcessRole::PluginHost', 'forged_origin_gate')
has('self.egress.deny_all', 'deny_all_gate')

# --- source hygiene --------------------------------------------------------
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
if tests < 12:
    fail('too_few_unit_tests %d' % tests)

# --- stable surfaces -------------------------------------------------------
api = API.read_text(encoding='utf-8')
if len([l for l in api.splitlines() if l.strip().startswith('pub use crate::')]) != 4:
    fail('v1_surface_changed')
lb = LICENSE.read_bytes()
if len(lb) != 35149 or b'Version 3, 29 June 2007' not in lb:
    fail('license_changed')
cargo = CARGO.read_text(encoding='utf-8')
if 'name = "kcu-core"' not in cargo or 'name = "kcu_core"' not in cargo:
    fail('kcu_crate_name_changed')
for banned in ('wasmtime', 'extism', 'tokio', 'reqwest', 'windows-sys', 'hmac =', 'sha2 ='):
    if banned in cargo:
        fail('new_crate ' + banned)
for old in ('pub mod api_registry;', 'pub mod runtime;', 'pub mod manifest;',
            'pub mod bus;', 'pub mod cli;', 'pub mod api_catalog;', 'pub mod inner_route;'):
    has(old, 'module_kept_' + old, mod)
if 'KCU_LOGIN_DIGEST_V1' not in LOGIN_LOCK.read_text(encoding='utf-8'):
    fail('104_login_lock_anchor_missing')

# --- kcu naming ------------------------------------------------------------
texts = []
for p in ROOT.rglob('*'):
    if not p.is_file() or p.suffix in {'.png', '.jpg', '.jpeg', '.gif', '.ico', '.zip', '.wasm', '.pdf'}:
        continue
    rel = str(p.relative_to(ROOT))
    if rel.startswith('.git/') or rel.startswith('target/'):
        continue
    try:
        texts.append(p.read_text(encoding='utf-8', errors='ignore'))
    except OSError:
        continue
all_text = ''.join(texts)
for must in ('kcu-core', 'kcu_core', 'kcu_pluginctl', 'kcu_plugin_init',
             'kcu_plugin_shutdown', 'KCU_PAT', 'KCU_LANG', 'KCU-7F3A',
             '[KCU] ', 'KcuLoginGuard', 'KCU_LOGIN_PAGE_V1', 'kcu_login_digest'):
    if must not in all_text:
        fail('kcu_name_missing ' + must)
for fresh in ('KcuNetGate', 'KcuNetDecision', 'KcuEgressPolicy', 'KCU_NET_GATE_ID',
              'kcu.plugin.net.request', 'kcu.plugin.net.response'):
    if fresh not in all_text:
        fail('new_kcu_name_missing ' + fresh)

# --- decision file ---------------------------------------------------------
for word in ('Chromium', 'Electron', 'Arcade', 'WFP', 'MSAL', 'PKCE', 'loopback',
             '52c1c88', 'E423', 'E424', 'Q-105', '106', 'PKCE', 'all_granted'):
    if word not in dec:
        fail('decision_missing ' + word)

print('PLUGIN_NET_GATE_GUARD_OK topology=separate_process_egress_denied '
      'default=deny_all phishing=denied credential=never '
      'pure_layer=yes unit_tests=%d kcu_names_kept v1_untouched license_verbatim'
      % tests)
