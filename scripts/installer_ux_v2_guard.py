#!/usr/bin/env python3
"""099：安装器 UX 第二版守护。

用户 099 更正：演示页必须是他给的 9 个设计稿 HTML 本身（不是自绘替代稿）；
按正常 Windows 安装器流程串页；安装时展示 3 页每 3 秒自动切；NE/SE 为定值不可切。

核：9 稿 base64 解码后逐字等于登记 SHA；标准流程表；3 秒轮播；
NE 定值；窗口 / 进度条三槽 / 全配置页 / 外链 / 公告；磁盘 9 稿与历史交付零改动。
"""
from pathlib import Path
import base64
import hashlib
import json
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/core/installer_ux.rs'
HTML = ROOT / 'demos/round-099-installer-ux.html'
OLD_HTML = ROOT / 'demos/round-098-installer-ux.html'
RB98 = ROOT / 'docs/records/round-098-full-readback.md'
RB = ROOT / 'docs/records/round-099-full-readback.md'
DEC = ROOT / 'docs/decisions/099-installer-ux-correction.md'
VER = ROOT / 'docs/verification/round-099.md'
SPEC = ROOT / 'docs/spec/99-round-099-instructions.txt'
CI = ROOT / '.github/workflows/ci.yml'
MAIN_UX = ROOT / 'demos/ui-full-kcu-paper.html'
PROG = ROOT / 'src/core/installer_progress.rs'

EXPECT = {
    'guide': '4d0adebf71fa555a',
    'showcase_ai': 'f5bab94773c7d41c',
    'showcase_plugin': '85b4e8a5bf8c8f32',
    'showcase_bird': '8ea6fe878fcdc33f',
    'install_ok': 'c6407cb4497906bb',
    'install_failed': 'e7b430575c22c519',
    'uninstall_wait': '98d4d32e3cf04563',
    'uninstall_ok': '7a44c6f560b3ecb4',
    'uninstall_failed': '4e87dbb4598b791b',
}


def fail(reason):
    print('INSTALLER_UX_V2_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, HTML, OLD_HTML, RB98, SPEC):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))
s = SRC.read_text(encoding='utf-8')
h = HTML.read_text(encoding='utf-8')
if len(h.encode('utf-8')) < 2_000_000:
    fail('html_too_small_design_pages_not_inlined')

# 1. 9 稿逐字内联：解码后 SHA-256 与登记值一致，且与 098 readback 表一致
m = re.search(r'const DESIGN = (\{.*?\});\nconst DESIGN_SHA', h, re.S)
if not m:
    fail('design_table_missing')
try:
    design = json.loads(m.group(1))
except ValueError:
    fail('design_table_not_json')
ms = re.search(r'const DESIGN_SHA = (\{.*?\});\n', h, re.S)
if not ms:
    fail('sha_table_missing')
try:
    shas = json.loads(ms.group(1))
except ValueError:
    fail('sha_table_not_json')
if len(design) != 9 or len(shas) != 9 or set(design) != set(EXPECT) or set(shas) != set(EXPECT):
    fail('design_page_set_mismatch %d/%d' % (len(design), len(shas)))
for k, b64 in design.items():
    try:
        raw = base64.b64decode(b64, validate=True)
    except Exception:
        fail('base64_bad ' + k)
    full = hashlib.sha256(raw).hexdigest()
    if shas.get(k) != full or full[:16] != EXPECT[k]:
        fail('design_sha_mismatch ' + k)
    if '<canvas' not in raw.decode('utf-8', 'replace'):
        fail('not_a_design_page ' + k)
    rb98 = RB98.read_text(encoding='utf-8')
    if EXPECT[k] not in rb98:
        fail('design_sha_not_registered_in_098 ' + k)
# 逐字等于用户给的 HTML：srcdoc 不做改写，工具条隐藏走 onload 动态注入
if 'frame.srcdoc = b64ToText(html);' not in h:
    fail('srcdoc_not_verbatim')
if 'st.textContent = ' not in h or "d.head.appendChild(st)" not in h:
    fail('toolbar_hide_not_dynamic')
if re.search(r"frame\.srcdoc\s*=.*?\+\s*'<style", h):
    fail('srcdoc_mutated')
if '<iframe id="designFrame"' not in h:
    fail('design_frame_missing')
# 9 稿没有复制进仓库独立文件
tracked = subprocess.check_output(['git', '-c', 'core.quotepath=false', 'ls-files'],
                                  cwd=ROOT, text=True).splitlines()
for name in ('引导安装页.html', '安装成功页.html', '卸载等待页.html'):
    if any(name in x for x in tracked):
        fail('design_html_copied_into_repo ' + name)

# 2. 正常 Windows 安装器流程表（Inno Setup / VS Installer / MSI 口径）
for needle in ('pub const WIZARD_FLOW: &[(&str, &str, &str)]',
               '"welcome", "guide"',
               '"license", "license"',
               '"select_components", "config"',
               '"select_destination", "config"',
               '"ready_to_install", "ready"',
               '"preparing_to_install", "installing"',
               '"installing", "installing"',
               '"finished", "install_ok"',
               '"failed", "install_failed"'):
    if needle not in s:
        fail('wizard_flow_missing ' + needle)
w0 = s.find('pub const WIZARD_FLOW')
w1 = s.find('];', w0) if w0 >= 0 else -1
if w0 < 0 or w1 < 0:
    fail('wizard_flow_table_unparseable')
flow_block = s[w0:w1]
if flow_block.count('("install",') != 9 or flow_block.count('("uninstall",') != 4:
    fail('wizard_flow_branch_count install=%d uninstall=%d' %
         (flow_block.count('("install",'), flow_block.count('("uninstall",')))
if 'const WIZARD_FLOW = [' not in h or h.count("['install',") + h.count("['uninstall',") != 13:
    fail('html_wizard_flow_missing')
for stage in ('license', 'config', 'ready'):
    if 'data-sheet="' + stage + '"' not in h:
        fail('standard_stage_page_missing ' + stage)
    # 逐页标注，不能只在别处留一句就算数
    block = re.search(r'<section class="sheet" data-sheet="' + stage + r'">(.*?)</section>', h, re.S)
    if not block or '按标准 Windows 安装器流程补页' not in block.group(1):
        fail('supplemented_page_not_labeled ' + stage)
for cid in ('core', 'assets', 'runtime', 'shortcuts', 'association', 'notice_pack'):
    if 'data-comp="' + cid + '"' not in h:
        fail('component_id_missing ' + cid)

# 3. 安装时展示 3 页每 3 秒自动切，不提供手动切换
for needle in ('pub const SHOWCASE_INTERVAL_MS: u32 = 3000',
               'pub const SHOWCASE_ROTATION: &[Showcase]',
               'pub fn next_showcase(cur: Showcase) -> Showcase'):
    if needle not in s:
        fail('rotation_constant_missing ' + needle)
if 'const SHOWCASE_INTERVAL_MS = 3000;' not in h:
    fail('html_interval_missing')
if "const SHOWCASE_ROTATION = ['showcase_ai','showcase_plugin','showcase_bird'];" not in h:
    fail('html_rotation_order_missing')
if re.search(r'state\.rotate\s*=\s*setInterval\(', h) is None:
    fail('auto_rotate_timer_missing')
if '}, SHOWCASE_INTERVAL_MS);' not in h:
    fail('interval_not_3000')
if 'state.showcase+1' not in h.replace(' ', ''):
    fail('rotation_not_advancing')
if 'btnSwitchSc' in h or '切换展示' in h:
    fail('manual_showcase_switch_present')
for tag in ('展示 1/3 · 每 3 秒自动切换', 'showcase_auto_switch'):
    if tag not in h:
        fail('auto_switch_evidence_missing ' + tag)
if h.count('展示 1/3 · 每 3 秒自动切换') != 2:
    fail('auto_switch_label_count=%d expected=2' % h.count('展示 1/3 · 每 3 秒自动切换'))

# 4. NE/SE 定值，用户不可切
for needle in ('pub const EDITION_FIXED: &str = EDITION_NE',
               'pub const EDITION_USER_SWITCHABLE: bool = false',
               'self.edition = EDITION_FIXED.to_string();\n        false'):
    if needle not in s:
        fail('edition_fixed_missing ' + needle)
if "const EDITION_FIXED = 'NE';" not in h:
    fail('html_edition_fixed_missing')
if 'data-ed=' in h or 'set_edition(' in h:
    fail('user_switchable_edition_present')
if 'NE（定值，用户不可切）' not in h or 'title="版本类型为定值，用户不可切"' not in h:
    fail('edition_fixed_not_surfaced')
# 098 的错误形态保留为历史，但 099 不得出现
if 'class="ed on"' in h:
    fail('edition_switch_ui_present_in_099')

# 5. 窗口：最小化 + 关闭、不可缩放、标题栏 40 + 原稿画布 450
for needle in ('pub const WINDOW_ACTIONS: &[&str] = &["minimize", "close"]',
               'pub const WINDOW_RESIZABLE: bool = false',
               'pub const WINDOW_MAXIMIZE: bool = false',
               'pub const WINDOW_WIDTH: u16 = 800',
               'pub const WINDOW_HEIGHT: u16 = 490',
               'pub const TITLEBAR_HEIGHT: u16 = 40',
               'pub const DESIGN_CANVAS_HEIGHT: u16 = 450'):
    if needle not in s:
        fail('window_constant_missing ' + needle)
if 'width:800px;height:490px' not in h.replace(' ', ''):
    fail('html_window_size_missing')
if 'resize:none' not in h or 'id="btnMin"' not in h or 'id="btnClose"' not in h:
    fail('window_chrome_missing')
if re.search(r'id="btnMax|title="最大化"', h):
    fail('maximize_button_present')

# 6. 外链 / 内置公告
if 'href="https://github.com/KCU-Studios"' not in h:
    fail('github_link_missing')
if "const NOTICE_BUILTIN = 'kcu内测';" not in h or '公告 · 内置' not in h:
    fail('builtin_notice_missing')
if 'pub const NOTICE_SOURCE: &str = "builtin"' not in s:
    fail('notice_source_missing')

# 7. 进度条三槽：展示下方、百分比右侧、安装内容下方
for needle in ('pub const BAR_STYLE: &str = "rounded_orange_white"',
               'pub const BAR_RADIUS_PX: u16 = 999',
               'pub const SLOT_ANCHOR: &str = "showcase_below"',
               'pub const SLOT_PERCENT: &str = "bar_right"',
               'pub const SLOT_CONTENT: &str = "bar_below"'):
    if needle not in s:
        fail('bar_constant_missing ' + needle)
if 'repeating-linear-gradient(135deg,var(--acc) 0 10px,#ffffff 10px 20px)' not in h:
    fail('orange_white_stripe_missing')
if 'border-radius:999px' not in h:
    fail('rounded_bar_missing')


def pos(needle):
    i = h.find(needle)
    if i < 0:
        fail('dom_anchor_missing ' + needle)
    return i


i_frame = pos('<iframe id="designFrame"')
i_block = pos('id="progressBlock"')
i_bar = pos('id="barFill"')
i_pct = pos('id="pct"')
i_cur = pos('id="curFile"')
if not (i_frame < i_block < i_bar < i_pct < i_cur):
    fail('progress_slot_order_wrong')
if "linear-gradient(to bottom,rgba(246,243,236,0)" not in h:
    fail('progress_overlay_gradient_missing')

# 8. 全配置页：6 组件 / 目录 / 逐字警告
WARN = '目录不合法，请选择英文目录或单击安装使用默认目录安装'
if h.count('data-comp="') != 6:
    fail('component_count=%d expected=6' % h.count('data-comp="'))
m_warn = re.search(r'<div id="dirWarn">([^<]*)</div>', h)
if not m_warn or WARN not in m_warn.group(1):
    fail('warning_div_not_verbatim')
ds = "const WARN = '" + WARN + "';"
if ds not in h:
    fail('warning_not_in_demo_data_source')
if 'id="dirInput"' not in h or 'dirIllegal' not in h or 'dir fallback' not in h:
    fail('dir_validation_or_fallback_missing')

# 9. 接线与单测
if 'pub mod installer_ux;' not in (ROOT / 'src/core/mod.rs').read_text():
    fail('mod_declaration_missing')
boot = (ROOT / 'src/core/boot.rs').read_text()
if '"core.installer_ux",' not in boot or boot.index('"core.installer_ux",') > boot.index('"dispatcher.launcher",'):
    fail('boot_order_wrong')
n_tests = len(re.findall(r'^    #\[test\]', s, re.M))
if n_tests != 19:
    fail('test_count=%d expected=19' % n_tests)
for name in ('showcase_rotates_every_three_seconds_in_fixed_order',
             'wizard_flow_follows_standard_windows_installer_order',
             'nine_design_pages_are_bound_to_standard_stages',
             'event_carries_no_edition_switch_and_no_design_source',
             'notice_is_builtin_and_edition_defaults_to_ne'):
    if name not in s:
        fail('test_missing ' + name)
# 099 新增的不可切断言必须存在
if 'assert!(!ux.set_edition("SE"))' not in s or 'assert!(!EDITION_USER_SWITCHABLE)' not in s:
    fail('edition_fixed_assertion_missing')

# 10. 四件套 / spec 逐字 / CI / 默认回显
if SPEC.stat().st_size != 140:
    fail('spec_not_140_bytes')
st = SPEC.read_text(encoding='utf-8')
for verbatim in ('这也不是我给你的html', '正常win安装器流程', '每3秒切一次', 'ne/se为定值', '用户不可切'):
    if verbatim not in st:
        fail('spec_verbatim_missing ' + verbatim)
if not re.search(r'^\s*- name: installer_ux_v2_guard\s*$', CI.read_text(), re.M):
    fail('ci_step_missing')
for p in (RB, DEC, VER):
    if not p.is_file() or p.stat().st_size < 4000:
        fail('four_piece_missing ' + str(p.relative_to(ROOT)))
for doc, label in ((RB.read_text(), 'readback'), (DEC.read_text(), 'decision')):
    for needle in ('原稿', '标准 Windows 安装器', '每 3 秒', '定值', '不可切',
                   'https://github.com/KCU-Studios', 'kcu内测', 'E397'):
        if needle not in doc:
            fail('user_request_not_echoed ' + label + '/' + needle)
if 'D-099-1' not in DEC.read_text() or 'D-099-9' not in DEC.read_text():
    fail('a203_default_echo_missing')

# 11. 历史交付零改动 / 零新增第三方 / 全仓凭据
diff = subprocess.check_output(
    ['git', 'status', '--porcelain', '--', 'demos/round-098-installer-ux.html',
     'src/core/installer_progress.rs', 'demos/ui-full-kcu-paper.html',
     'docs/records/round-094-feature-regrouping.txt',
     'docs/records/round-095-coverage-gaps.txt',
     'docs/records/round-096-behavior-chains.txt',
     'docs/records/round-097-full-readback.md'],
    cwd=ROOT, text=True).strip()
if diff:
    fail('prior_deliverable_modified ' + diff.splitlines()[0])
if (ROOT / 'demos/round-098-installer-ux.html').stat().st_size < 25000:
    fail('098_demo_removed_history_rewritten')
dirty = subprocess.check_output(['git', 'status', '--porcelain', '--',
                                 'Cargo.toml', 'Cargo.lock', 'vendor/'],
                                cwd=ROOT, text=True).strip()
if dirty:
    fail('cargo_or_vendor_changed ' + dirty.splitlines()[0])
needle = 'gh' + 'p_'
r = subprocess.run(['git', 'grep', '-l', '-I', '-E', needle, '--', '.'],
                   cwd=ROOT, capture_output=True, text=True)
if r.returncode not in (0, 1):
    fail('credential_scan_failed rc=' + str(r.returncode))
if r.returncode == 0 and r.stdout.strip():
    fail('credential_literal ' + r.stdout.strip().splitlines()[0])
# src 不落完整 URL / 中文界面文案
if 'https://' in s:
    fail('full_url_literal_in_src')

print('INSTALLER_UX_V2_GUARD_OK design_pages=9 verbatim interval_ms=3000 rotation=3 '
      'edition=NE_FIXED wizard_flow=13 window=800x490 min_close_fixed '
      'progress_slots=3 config=6comp_dir_warn history_unchanged no_credential')
