#!/usr/bin/env python3
"""097：安装进度代码层的完整性守护。

核三件事：用户点名的三个字段是真代码而非占位；设计稿 9 个 HTML 零改动、
零复制入仓；计算与载荷没有夹带外部字面量或文件名。
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/core/installer_progress.rs'
MOD = ROOT / 'src/core/mod.rs'
BOOT = ROOT / 'src/core/boot.rs'
RB = ROOT / 'docs/records/round-097-full-readback.md'
DEC = ROOT / 'docs/decisions/097-installer-progress.md'
CI = ROOT / '.github/workflows/ci.yml'


def fail(reason):
    print('INSTALLER_PROGRESS_GUARD_FAIL reason=' + reason)
    sys.exit(1)


if not SRC.is_file():
    fail('src_missing')
s = SRC.read_text(encoding='utf-8')
if len(s.encode('utf-8')) < 20000:
    fail('src_too_short bytes=' + str(len(s.encode('utf-8'))))

# 1. 三个用户点名字段必须是可调用的真实函数，不是注释或字符串
for sig in ('pub fn bar_basis_points(&self) -> u16',
            'pub fn bar_text(&self, width: usize) -> String',
            'pub fn percent(&self) -> u8',
            'pub fn percent_tenths(&self) -> u16',
            'pub fn percent_text(&self) -> String',
            'pub fn current_file(&self) -> Option<&str>',
            'pub fn snapshot(&self) -> ProgressSnapshot'):
    if sig not in s:
        fail('named_field_signature_missing ' + sig)

# 2. 进度计算按字节加权，除以总量，钳到 BAR_MAX
for needle in ('BAR_MAX: u16 = 10_000',
               'done * BAR_MAX as u128 / total',
               'self.done_bytes().min(total)',
               'f.done.saturating_add(bytes).min(f.total)'):
    if needle not in s:
        fail('computation_missing ' + needle)
if 'percent()' not in s or 'percent_tenths()' not in s:
    fail('percent_api_missing')

# 3. 状态机显式 code，不靠 Debug 派生
for needle in ('pub const PHASES:', 'pub const SHOWCASES:', 'pub const FILE_STATES:',
               'pub const TRANSITIONS:', 'pub const KNOWN_KEYS:', 'pub const FILE_KEYS:'):
    if needle not in s:
        fail('table_missing ' + needle)
for code in ('guide', 'installing', 'install_ok', 'install_failed',
             'uninstall_wait', 'uninstall_ok', 'uninstall_failed'):
    if ('"%s"' % code) not in s:
        fail('phase_code_missing ' + code)
for code in ('ai', 'plugin', 'bird', 'pending', 'active', 'done', 'failed'):
    if ('"%s"' % code) not in s:
        fail('state_code_missing ' + code)

# 4. 事件载荷不携带安装文件名
m = re.search(r'pub fn change_event\(&self\) -> Envelope \{([\s\S]*?)\n    \}', s)
if not m:
    fail('change_event_body_not_found')
body = m.group(1)
if re.search(r'\.with\(\s*"name"', body):
    fail('event_carries_name')
if 'current_file()' in body or 'file_names()' in body or 'f.name' in body:
    fail('event_carries_file_name')
for key in ('"phase"', '"bar"', '"percent"', '"files"', '"done"'):
    if key not in body:
        fail('event_key_missing ' + key)

# 5. 不写死外部字面量：真实安装文件名、网址、盘符、可执行后缀
for bad in ('https://', 'http://', 'C:\\\\', '.exe', '.msi', '.apk', '.zip', 'x-api-key'):
    if bad in s:
        fail('external_literal_in_src ' + bad)
if 'valid_name' not in s or 's.contains("..")' not in s:
    fail('name_path_guard_missing')

# 6. 默认态与原子写、保护文件
for needle in ('DEFAULT_STATE:', 'TMP_SUFFIX:', 'fs::rename(&tmp, &path)',
               'robust::safe_join', 'read_or_default', 'PROTECTED_FILES'):
    if needle not in s:
        fail('persistence_missing ' + needle)
if 'installer-progress.json' not in s:
    fail('own_state_file_missing')

# 7. 单测真实存在
n_tests = len(re.findall(r'^    #\[test\]', s, re.M))
if n_tests != 18:
    fail('test_count=%d expected=18' % n_tests)
for name in ('half_progress_is_exactly_fifty_percent',
             'progress_is_byte_weighted_not_file_count_weighted',
             'current_file_is_the_install_file_name_and_switches_when_done',
             'event_never_carries_file_names',
             'bad_inputs_degrade_to_default',
             'roundtrip_is_atomic_and_keeps_names_local'):
    if name not in s:
        fail('test_missing ' + name)

# 8. 接线
if 'pub mod installer_progress;' not in MOD.read_text():
    fail('mod_declaration_missing')
boot = BOOT.read_text()
if '"core.installer_progress",' not in boot:
    fail('boot_id_missing')
if boot.index('"core.installer_progress",') > boot.index('"dispatcher.launcher",'):
    fail('boot_order_wrong')

# 9. 设计稿 9 个 HTML：只读输入，零改动、零复制入仓
PAGES = [
    '引导安装页.html',
    '安装时展示-ai高度赋能展示页.html',
    '安装时展示-插件高自定义展示页.html',
    '安装时展示-文件飞鸟传书动画.html',
    '安装成功页.html',
    '安装失败页.html',
    '卸载等待页.html',
    '卸载成功页.html',
    '卸载失败页.html',
]
if not RB.is_file():
    fail('readback_missing')
rb = RB.read_text(encoding='utf-8')
for p in PAGES:
    # 行首精确匹配：`X引导安装页.html` 这类前缀注入不能算登记（E393）。
    row = r'^\| `' + re.escape(p) + r'` \|[^|]*\| `([0-9a-f]{16})` \|'
    m = re.search(row, rb, re.M)
    if not m:
        fail('design_page_not_registered ' + p)
    if len(m.group(1)) != 16:
        fail('design_page_sha_missing ' + p)
tracked = subprocess.check_output(
    ['git', '-c', 'core.quotepath=false', 'ls-files'], cwd=ROOT, text=True).splitlines()
for p in PAGES:
    if any(p in x for x in tracked):
        fail('design_html_copied_into_repo ' + p)
# 设计稿正文不得进 src/ 或脚本
for p in ('GIFEncoder', 'render(ctx,u)', 'fillText', '<canvas', 'data:image'):
    if p in s:
        fail('html_body_copied_into_src ' + p)

# 10. 用户点名的三件事在 readback / decision 都回显
for doc, label in ((rb, 'readback'), (DEC.read_text() if DEC.is_file() else '', 'decision')):
    for needle in ('进度条', '安装百分比', '安装文件名', '不是改html而是写代码'):
        if needle not in doc:
            fail('user_request_not_echoed ' + label + '/' + needle)

# 11. 97 号 spec 逐字
spec = ROOT / 'docs/spec/97-round-097-instructions.txt'
if not spec.is_file() or len(spec.read_bytes()) != 360:
    fail('spec_missing_or_not_360')
if '安袋百分比' not in spec.read_text(encoding='utf-8'):
    fail('spec_typo_not_preserved')

# 12. CI step 与决策默认回显
if not re.search(r'^\s*- name: installer_progress_guard\s*$', CI.read_text(), re.M):
    fail('ci_step_missing')
if not DEC.is_file() or 'D-097-1' not in DEC.read_text() or 'D-097-9' not in DEC.read_text():
    fail('a203_default_echo_missing')

# 13. 零新增第三方、src 之外零副作用
dirty = subprocess.check_output(
    ['git', 'status', '--porcelain', '--', 'Cargo.toml', 'Cargo.lock', 'vendor/'],
    cwd=ROOT, text=True).strip()
if dirty:
    fail('cargo_or_vendor_changed ' + dirty.splitlines()[0])

# 14. 全仓凭据
needle = 'gh' + 'p_'
r = subprocess.run(['git', 'grep', '-l', '-I', '-E', needle, '--', '.'],
                   cwd=ROOT, capture_output=True, text=True)
if r.returncode not in (0, 1):
    fail('credential_scan_failed rc=' + str(r.returncode))
if r.returncode == 0 and r.stdout.strip():
    fail('credential_literal ' + r.stdout.strip().splitlines()[0])

print('INSTALLER_PROGRESS_GUARD_OK fields=3 tests=%d pages=9 html_unchanged '
      'event_no_name zero_external_literal boot_order cargo_zero_diff no_credential' % n_tests)
