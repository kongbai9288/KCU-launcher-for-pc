#!/usr/bin/env python3
"""098：安装器 UX 代码层与演示页完整性守护。

核：9 页内容入代码、窗口控件、外链、内置公告、NE、进度条三槽、
全配置页组件 / 目录 / 逐字警告、按钮集合；设计稿 9 个 HTML 零改动零入仓。
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'src/core/installer_ux.rs'
PROGRESS = ROOT / 'src/core/installer_progress.rs'
MOD = ROOT / 'src/core/mod.rs'
BOOT = ROOT / 'src/core/boot.rs'
HTML = ROOT / 'demos/round-098-installer-ux.html'
RB = ROOT / 'docs/records/round-098-full-readback.md'
DEC = ROOT / 'docs/decisions/098-installer-ux.md'
CI = ROOT / '.github/workflows/ci.yml'
MAIN_UX = ROOT / 'demos/ui-full-kcu-paper.html'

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


def fail(reason):
    print('INSTALLER_UX_GUARD_FAIL reason=' + reason)
    sys.exit(1)


for p in (SRC, HTML, PROGRESS, MAIN_UX):
    if not p.is_file():
        fail('missing ' + str(p.relative_to(ROOT)))
s = SRC.read_text(encoding='utf-8')
h = HTML.read_text(encoding='utf-8')
if len(s.encode('utf-8')) < 20000:
    fail('src_too_short')
if len(h.encode('utf-8')) < 18000:
    fail('html_too_short')

# 1. 代码层常量与函数签名
for sig in ('pub fn github_org_url() -> String',
            'pub fn validate_install_dir(s: &str) -> DirVerdict',
            'pub fn set_install_dir(&mut self, dir: &str) -> DirVerdict',
            'pub fn apply_install(&mut self) -> String',
            'pub fn page_for(&self, phase: Phase, showcase: Showcase) -> &\'static str',
            'pub fn view_model(&self, progress: &InstallerProgress) -> Value',
            'pub fn change_event(&self, progress: &InstallerProgress) -> Envelope',
            'pub fn click_button(&mut self, id: &str) -> bool'):
    if sig not in s:
        fail('signature_missing ' + sig)

# 2. 窗口：最小化 + 关闭，不可缩放，无最大化，固定 800x450
for needle in ('pub const WINDOW_ACTIONS: &[&str] = &["minimize", "close"]',
               'pub const WINDOW_RESIZABLE: bool = false',
               'pub const WINDOW_MAXIMIZE: bool = false',
               'pub const WINDOW_WIDTH: u16 = 800'):
    if needle not in s:
        fail('window_constant_missing ' + needle)
# 099：标题栏 40 + 原稿画布 450 = 490，A240/A262 动态持有不再写死 450
m_h = re.search(r'pub const WINDOW_HEIGHT: u16 = (\d+);', s)
if not m_h or int(m_h.group(1)) < 450:
    fail('window_height_missing_or_too_small')
if 'resize:none' not in h:
    fail('html_resize_none_missing')
if 'width:800px;height:450px' not in h.replace(' ', ''):
    fail('html_fixed_size_missing')
for bid in ('btnMin', 'btnClose'):
    if 'id="' + bid + '"' not in h:
        fail('window_button_missing ' + bid)
if re.search(r'id="btnMax|title="最大化"', h):
    fail('maximize_button_present')

# 3. 外链：部件拼接，src 不落完整 URL；HTML 里逐字
for needle in ('pub const GITHUB_SCHEME: &str = "https"',
               'pub const GITHUB_HOST: &str = "github.com"',
               'pub const GITHUB_ORG: &str = "KCU-Studios"',
               'format!("{}://{}/{}", GITHUB_SCHEME, GITHUB_HOST, GITHUB_ORG)'):
    if needle not in s:
        fail('github_part_missing ' + needle)
if 'https://' in s:
    fail('full_url_literal_in_src')
if 'href="https://github.com/KCU-Studios"' not in h:
    fail('html_github_link_missing')
if 'https://github.com/KCU-Studios' not in h:
    fail('html_github_url_missing')

# 4. 内置公告 / NE 默认
for needle in ('pub const NOTICE_BUILTIN_KEY: &str = "installer.notice.builtin"',
               'pub const NOTICE_SOURCE: &str = "builtin"',
               'pub const EDITION_DEFAULT: &str = EDITION_NE',
               'pub const EDITION_NE: &str = "NE"',
               'pub const EDITION_SE: &str = "SE"'):
    if needle not in s:
        fail('notice_or_edition_missing ' + needle)
if "'installer.notice.builtin': 'kcu内测'" not in h:
    fail('html_notice_text_missing')
if 'kcu内测' not in h:
    fail('html_builtin_notice_missing')
if re.search(r'<span class="ed on" data-ed="NE">NE</span>', h) is None:
    fail('html_ne_not_default')
if 'data-ed="SE"' not in h:
    fail('html_se_missing')

# 5. 进度条：圆角、橙白相间、三槽
for needle in ('pub const BAR_STYLE: &str = "rounded_orange_white"',
               'pub const BAR_RADIUS_PX: u16 = 999',
               'pub const BAR_TRACK_COLOR: &str = "#ffffff"',
               'pub const BAR_FILL_COLOR: &str = "#ff6a3d"',
               'pub const SLOT_ANCHOR: &str = "showcase_below"',
               'pub const SLOT_PERCENT: &str = "bar_right"',
               'pub const SLOT_CONTENT: &str = "bar_below"'):
    if needle not in s:
        fail('bar_constant_missing ' + needle)
if 'border-radius:999px' not in h:
    fail('html_bar_rounded_missing')
if 'repeating-linear-gradient(135deg,var(--acc) 0 10px,#ffffff 10px 20px)' not in h:
    fail('html_orange_white_stripe_missing')
# DOM 顺序：showcase 在 progress-block 之前；pct 在 bar-track 之后；curFile 在 bar-row 之后
def pos(needle):
    i = h.find(needle)
    if i < 0:
        fail('dom_anchor_missing ' + needle)
    return i


i_show = pos('id="showcaseBox"')
i_block = pos('id="progressBlock"')
i_track = pos('id="barFill"')
i_pct = pos('id="pct"')
i_cur = pos('id="curFile"')
if not (i_show < i_block < i_track < i_pct < i_cur):
    fail('progress_slot_order_wrong')
if '安装时展示' not in h:
    fail('showcase_label_missing')

# 6. 全配置页：组件 / 目录 / 逐字警告
if h.count('data-comp="') != 6:
    fail('component_count=%d expected=6' % h.count('data-comp="'))
if 'id="dirInput"' not in h or 'id="dirWarn"' not in h:
    fail('dir_input_or_warn_missing')
WARN = '目录不合法，请选择英文目录或单击安装使用默认目录安装'
if WARN not in h:
    fail('verbatim_warning_missing')
m_warn = re.search(r'<div id="dirWarn">([^<]*)</div>', h)
if not m_warn or WARN not in m_warn.group(1):
    fail('warning_div_not_verbatim')
ds_anchor = "'installer.dir.illegal': '"
if ds_anchor not in h:
    fail('warning_demo_data_anchor_missing')
if WARN not in h.split(ds_anchor, 1)[1].split("'", 1)[0]:
    fail('warning_not_in_demo_data_source')
for needle in ('pub const COMPONENTS: &[(&str, bool, bool)]',
               'pub const DIR_ILLEGAL_KEY: &str = "installer.dir.illegal"',
               'pub const DEFAULT_INSTALL_DIR: &str = "C:/KCU/Launcher"'):
    if needle not in s:
        fail('config_constant_missing ' + needle)
if '!s.is_ascii()' not in s:
    fail('non_english_check_missing')
if 'self.install_dir = DEFAULT_INSTALL_DIR.to_string();' not in s:
    fail('default_fallback_missing')

# 7. 九页内容映射与按钮
if 'pub const PAGES: &[(&str, &str, &str)]' not in s:
    fail('pages_table_missing')
for pid in ('guide', 'showcase_ai', 'showcase_plugin', 'showcase_bird',
            'install_ok', 'install_failed', 'uninstall_wait', 'uninstall_ok', 'uninstall_failed'):
    if '("' + pid + '",' not in s:
        fail('page_code_missing ' + pid)
for dp in ('guide', 'config', 'installing', 'install_ok', 'install_failed',
           'uninstall_wait', 'uninstall_ok', 'uninstall_failed'):
    if 'data-page="' + dp + '"' not in h:
        fail('html_page_missing ' + dp)
for sc in ('ai', 'plugin', 'bird'):
    if 'data-sc="' + sc + '"' not in h:
        fail('html_showcase_missing ' + sc)
# 9 页设计稿可见文案逐字入演示数据源
for text in ('©2026 kongbai9288保留所有权', '安装>', '启动器已就绪', '安装未能完成',
             '原因未知，请稍后重试', '感谢使用', '期待下次再遇！', '卸载完成', '后会有期',
             '文 件 · 秒 送 手 机', '终端 × 自动化 AI', '插件深度切换', '0.1.01'):
    if text not in h:
        fail('design_page_text_missing ' + text)
if 'pub const BUTTONS: &[&str]' not in s:
    fail('buttons_table_missing')
b0 = s.find('pub const BUTTONS')
b1 = s.find('];', b0) if b0 >= 0 else -1
if b0 < 0 or b1 < 0:
    fail('buttons_table_unparseable')
btn_block = s[b0:b1]
n_buttons = len(re.findall(r'"([a-z_]+)"', btn_block))
if n_buttons < 18:
    fail('button_count=%d too_small' % n_buttons)

# 8. 代码层单测数量
n_tests = len(re.findall(r'^    #\[test\]', s, re.M))
if n_tests < 15:
    fail('test_count=%d expected>=15' % n_tests)
for name in ('window_has_only_minimize_and_close_and_is_fixed',
             'github_link_points_to_kcu_studios_org',
             'non_english_directory_is_illegal_and_english_is_valid',
             'illegal_dir_shows_warning_and_install_uses_default',
             'nine_design_pages_are_mapped_to_phases',
             'view_model_binds_progress_three_fields_and_page'):
    if name not in s:
        fail('test_missing ' + name)

# 9. view_model 绑定 097 三字段
for key in ('"bar": snap.bar_basis_points', '"percent": snap.percent',
            '"current_file": snap.current_file', '"page": self.page_for'):
    if key not in s:
        fail('view_model_binding_missing ' + key)

# 10. 接线
if 'pub mod installer_ux;' not in MOD.read_text():
    fail('mod_declaration_missing')
boot = BOOT.read_text()
if '"core.installer_ux",' not in boot:
    fail('boot_id_missing')
if boot.index('"core.installer_ux",') > boot.index('"dispatcher.launcher",'):
    fail('boot_order_wrong')

# 11. 设计稿 9 页零改动零入仓；097 交付物零改动
if not RB.is_file():
    fail('readback_missing')
rb = RB.read_text(encoding='utf-8')
for p in PAGES:
    row = r'^\| `' + re.escape(p) + r'` \|[^|]*\| `([0-9a-f]{16})` \|'
    if not re.search(row, rb, re.M):
        fail('design_page_not_registered ' + p)
tracked = subprocess.check_output(
    ['git', '-c', 'core.quotepath=false', 'ls-files'], cwd=ROOT, text=True).splitlines()
for p in PAGES:
    if any(p in x for x in tracked):
        fail('design_html_copied_into_repo ' + p)
for bad in ('GIFEncoder', 'render(ctx,u)', '<canvas'):
    if bad in s or bad in h:
        fail('design_source_copied ' + bad)
# 097 模块与主 UX 页零改动
diff = subprocess.check_output(['git', 'status', '--porcelain', '--',
                                'src/core/installer_progress.rs', 'demos/ui-full-kcu-paper.html'],
                               cwd=ROOT, text=True).strip()
if diff:
    fail('prior_deliverable_modified ' + diff.splitlines()[0])

# 12. 用户口径回显
for doc, label in ((rb, 'readback'), (DEC.read_text() if DEC.is_file() else '', 'decision')):
    for needle in ('最小化', '关闭', '不可缩放', 'https://github.com/KCU-Studios',
                   'kcu内测', '全配置页', '安装组件', '安装目录', '进度条', '百分比'):
        if needle not in doc:
            fail('user_request_not_echoed ' + label + '/' + needle)

# 13. 98 号 spec 逐字
spec = ROOT / 'docs/spec/98-round-098-instructions.txt'
if not spec.is_file() or len(spec.read_bytes()) != 529:
    fail('spec_missing_or_not_529')
st = spec.read_text(encoding='utf-8')
for verbatim in ('润角', '“kcu内测〞', 'ne/se选ne', '橙白相间', '非英文目录会警告'):
    if verbatim not in st:
        fail('spec_verbatim_missing ' + verbatim)

# 14. CI step / decision 默认回显
if not re.search(r'^\s*- name: installer_ux_guard\s*$', CI.read_text(), re.M):
    fail('ci_step_missing')
if not DEC.is_file() or 'D-098-1' not in DEC.read_text() or 'D-098-9' not in DEC.read_text():
    fail('a203_default_echo_missing')

# 15. 零新增第三方 / 全仓凭据
dirty = subprocess.check_output(
    ['git', 'status', '--porcelain', '--', 'Cargo.toml', 'Cargo.lock', 'vendor/'],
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

print('INSTALLER_UX_GUARD_OK pages=9 tests=%d buttons=%d window=min_close_fixed '
      'github_org notice_builtin edition_NE bar=rounded_orange_white slots=3 '
      'config=6comp_dir_warn design_html_unchanged main_ux_unchanged no_credential' %
      (n_tests, n_buttons))
