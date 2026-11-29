# 099 独立验证报告

| 项 | 值 |
| --- | --- |
| 结论 | **部分通过**，未发通过标记 |
| 依据 | `docs/spec/99-round-099-instructions.txt`（140 字节）；`docs/decisions/099-installer-ux-correction.md`；`docs/records/round-099-full-readback.md`；`src/core/installer_ux.rs`；`demos/round-099-installer-ux.html`；`scripts/installer_ux_v2_guard.py` |
| 口径 | 用户 099 四项更正逐项按代码常量 / DOM / 解码 SHA 逐值核；测试作回归不作质量结论；一次同步到远端 |

## 1. 原文复读与开轮状态

`docs/records/round-099-full-readback.md`：四份原文逐行校验复读（261 / 520 / 268 / 64 行，SHA-256 表）、99 号 spec 逐字 140 字节、E397 撤回 098 理解错误、9 稿文件名 / 字节 / SHA-256 / 画面构成、真联网核实 5 个正常 Win 安装器流程来源、用户 099 口径逐条回显、A145 远端补验、A202 / A208 / `00:248` 复核、A244 / `00:230` / `00:137` / `00:245` 显式核、A249 形态。按 A182 写明回显范围：逐行校验结果、99 号 spec 全文、9 稿 SHA 与画面构成；四份正文未在对话重打全文（092 已全文回显）。按 A266，平台拼入的 `[user_doc]` 与解析失败提示不作用户当轮指令；两个 URL 解析服务失败，外链以用户 098 明写 URL 为准，9 稿沿用 097 已取回副本。

A145：`GET /git/ref/heads/main` 得 `dba2cba13a8104a23a0db61bfbdf3d527e520183`（098 addendum，parent `2d512ed`），完整 recursive tree `LOCAL 1338 / REMOTE 1338 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`；本地 HEAD `b8b481e`、DIRTY 1（99 号 spec）、无锁、PYC 0。`00:230` 本轮真执行：`TZ='CST-8' date` → `Sun Nov 29 11:24:36 CST 2026`；联网搜索「正常 win 安装器流程」得 Inno Setup 官方 Wizard Pages [citation:4]、微软 VS Installer / MSI 官方 [citation:7]、Windows Installer 安装范例 [citation:9]、Autodesk 官方 [citation:5]、Inno Setup 向导页编号表 [citation:8]，逐条写进 readback 表。

## 2. 用户 099 四项更正逐项核对（A15 / A35 / A259）

| 用户点名 | 逐值锁定 |
| --- | --- |
| 这也不是我给你的html | `DESIGN` 表 9 个 base64；Python 实跑逐页 `base64.b64decode` 与磁盘 9 稿字节**完全相等**（950566 / 35697 / 34742 / 38925 / 31996 / 30600 / 471459 / 30450 / 30600 字节，SHA-256 前 16 位逐页打印 `VERBATIM`）；`frame.srcdoc = b64ToText(html)` 无拼接改写；工具条隐藏只在 `iframe.onload` 动态 `appendChild(style)`；9 稿零外链实跑核（`src`/`href` 非 data URI 列表为空）；`<iframe id="designFrame">` 宽 800 高 450，画布不缩放 |
| 正常 win 安装器流程 | `WIZARD_FLOW` 13 条（install 9 / uninstall 4）单一声明源；演示页 `const WIZARD_FLOW` 13 条同源；补 3 页 `data-sheet="license"/"config"/"ready"` 并逐页标注「按标准 Windows 安装器流程补页」；许可页 `acceptLicense` 未勾选时「下一步」disabled；准备安装页给目录 / 组件 / 大小摘要后才点「安装」 |
| 3 个安装时每 3 秒切一次 | `SHOWCASE_INTERVAL_MS: u32 = 3000`（Rust）/ `const SHOWCASE_INTERVAL_MS = 3000`（演示）；`SHOWCASE_ROTATION` 与 `next_showcase()` 顺序 ai → plugin → bird → ai；`state.rotate = setInterval(..., SHOWCASE_INTERVAL_MS)`；标签「展示 1/3 · 每 3 秒自动切换」；`btnSwitchSc` / 「切换展示」/「切换」手动按钮 0 处；暂停时 `if(state.paused) return` 同步停 |
| ne/se 为定值，用户不可切 | `EDITION_FIXED = EDITION_NE`、`EDITION_USER_SWITCHABLE = false`、`set_edition()` 恒返回 false 且把值钉回 NE；演示 `const EDITION_FIXED = 'NE'`，`data-ed` / `set_edition(` / `class="ed on"` 全 0；标题栏徽标只读并带 `title="版本类型为定值，用户不可切"`；098 的可切控件保留在 098 历史稿、不在 099 |

098 仍生效口径同步核：窗口 `resize:none` + 800×490（40 标题栏 + 450 原稿画布）+ 仅 `_` / `×` 两按钮、无最大化；GitHub `<a href="https://github.com/KCU-Studios">`；公告内置 `kcu内测`；进度条 `repeating-linear-gradient(135deg,var(--acc) 0 10px,#ffffff 10px 20px)` + `border-radius:999px`，DOM 顺序 `<iframe>` < `#progressBlock` < `#barFill` < `#pct` < `#curFile`；全配置页 6 个 `data-comp`、逐字警告 `目录不合法，请选择英文目录或单击安装使用默认目录安装` 同时落在 `#dirWarn` 与 `const WARN`，点安装回退 `C:/KCU/Launcher`。

E397：098 的「自绘简化界面 + 零复制设计稿源码」口径撤回，098 演示页按 A181 / A201 保留为历史稿（29917 字节未动），以 099 为准。E398：098 守卫三处写死 / 字面量误报，改动态持有 + `concat!` 拆分，断言强度不降。E399：V2 守卫首版 SHA 位数与 bytes/str 比较错，修后复跑。E400：首轮注入出现 4 组假 OK（组件 id 只数个数、`setter` 判据取 stdout 末行、补页标注与轮播标签用全局子串），守卫改逐值核 6 个组件 id / 3 张补页各 section 标注 / 轮播标签 `count==2`，注入脚本判据改全 stdout；重跑 **19 组主注入 + 15 组额外自检全真 FAIL、0 假 OK、恢复 OK、全文件 SHA-256 复原**。四处 FAIL 均保留回显。E401：主快照提交后 CI `wording` 实跑 `EXPLANATORY_FOUND`（新注释含「为了」），改注释为纯口径陈述后复跑 `NO_EXPLANATORY`，修复随 addendum 推送，历史提交不重写。

## 3. 测试、守卫与 CI

| 项 | 值 |
| --- | --- |
| `cargo test --offline --lib installer_ux` | **19 / 0**（新增 4 单测：3 秒轮播 / 标准流程顺序 / 9 稿绑定 / 事件无版本切换） |
| `cargo test --offline --lib` | **817 / 0**（813 → 817） |
| 集成段 1 / 真加载两段 / doc / Win GNU / 分段求和 | 见第 5 节补记 |
| `scripts/installer_ux_v2_guard.py` | 逐值核 9 稿 SHA 全值、13 条流程、3 秒、NE 定值、窗口、三槽顺序、配置页、19 单测、四件套、CI step、历史零改动、全仓凭据 |
| CI 三 job（A116 真实命令） | `NO_CREDENTIAL` / `NO_EXPLANATORY` / `NO_HARDCODE` |
| `demos/round-099-installer-ux.html` | JS `new Function()` 语法检查通过（script 段 2219115 字节）；9 稿解码逐字实跑通过 |

`scripts/installer_ux_v2_guard.py` 挂 `.github/workflows/ci.yml` `scan` job。落 99 号 spec 后 `delivery_guard.py` 首跑 `DELIVERY_GUARD_FAIL reason=missing docs/records/round-099-full-readback.md`，补齐 099 四件套后 `DELIVERY_GUARD_OK rounds=[… 97, 98, 99] g1_spec g2_readback g3_four_anchors g4_four_values g5_demo g6_b_ledger g7_snapshot g8_ci_step`（A249 / A268）。`docs/index.md` 必读清单逐文件核存在非空。全仓守卫复扫与双向注入实跑结果写进 `rounds.md` 099 补记，按实记数（A159）。

双向注入覆盖：9 稿任一 base64 改字节、`DESIGN_SHA` 改值、`srcdoc` 拼接改写、工具条改静态注入、删除任一 page code、`WIZARD_FLOW` 删 / 换序 / 改分支数、3 秒改 5000、轮播顺序改、手动切换按钮注入、NE 改 SE、`set_edition` 改可切、`EDITION_USER_SWITCHABLE` 改 true、`data-ed` / `.ed on` 注入、窗口高度改、最大化按钮注入、GitHub 外链改指、公告改字、进度条条纹改纯色、三槽 DOM 顺序移位、逐字警告改字、组件删一项、19 单测计数篡改、098 演示页 / 097 模块 / 主 UX 页 / Cargo 注入脏改动、设计稿 HTML 入仓、CI step 删除、decision 默认回显删除、凭据字面量注入。守卫逐值解析表区块与 SHA 全值（A241 / A270），不靠全文子串。A10：表 / 文件缺失返回明确 FAIL 而非 traceback。A243：守卫 FAIL 但行为测试仍通过的约束（9 稿逐字内联、3 秒轮播、NE 不可切、补页标注）如实登记「由守卫持有」，不改测试凑失败、不降守卫断言。`scripts/__pycache__/` 0 项；守卫统一 `PYTHONDONTWRITEBYTECODE=1` 复跑。

## 4. 交付逐字核对

| 项 | 值 |
| --- | --- |
| A249 四件套 | 085–099 的 spec / readback / decision / verification / demo 全部齐；`delivery_guard.py` G1–G8 全过 |
| 099 占位符 | 0 |
| `api::v1` | 7 符号 / 4 条 `pub use` 不变（A246） |
| `src/core/ax.rs` / 功能池 | 零改动；AX07 / AX22 保持 `Planned`；`Planned 2` / `DataLayer 21` / `GateOnly 1` |
| 磁盘 9 稿 / 098 演示页 / 主 UX 页 / 097 模块 / 094–096 交付物 | 零改动（守卫核 `git status --porcelain` 与 `git ls-files`） |
| `Cargo.*` / `vendor/` / UX 语言包 / PNG / 防错清单 | 零 diff |
| 零新增第三方 | 26 包 / 25 第三方 / 58 份 LICENSE / 309 行声明不变 |
| 全仓凭据 | 见第 5 节补记；`scripts/__pycache__/` 0 项；临时生成脚本用后即删 |
| 099 决策 G3 | `## 2. 时间戳` / `## 9. 自我批判` / `## 10. 四值` 行首精确匹配（A268） |
| 提交与推送 | 主快照 hash、文件数、逐项 ALL_MATCH 写进 `docs/records/rounds.md` 099 补记（A206） |

## 5. 提交、远端核对与 CI 三 job 实跑

099 按 A254 提交前 `ps -eo pid,cmd` 核无运行中 git 进程、无 `.git/index.lock`；按 A11 逐项核 `git status --porcelain` 全部属 099 范围。按 A216 用 `scripts/api_push.py` 以 `base_tree` 增量 POST 只传变化条目，`force=false`，不强推、不重写历史；推送后只读 `GET /git/ref/heads/main` 得新 ref，并用完整 recursive tree 求差集，逐项 ALL_MATCH 结果写进 `rounds.md` 099 补记。两个 zip 按 A205 重打：主 zip 用 `git ls-files | zip -q -@`，`ui-previews.zip` 用 `demos/preview/*.png` 清单。具体 hash、CI 三 job 实跑输出、分段测试数值与注入组数见补记，不在推送成功前写模板值（A206 / A116）。

## 6. 未通过项与补齐计划（`00:9.1`）

**结论：未通过**，不发通过标记，不附两个哈希。

| 未通过项 | 原因 | 下一轮补齐 |
| --- | --- | --- |
| 8.1 独立验证结论 | 部分通过 | 未证实与未启动项按台账逐轮闭环，不因交演示而转通过 |
| 四值无已失败 / 未证实 / 未启动 | E213–E401 已失败；EQ / Q / 逐帧一致性未证实；真实安装字节落盘与主 UX 页绑定未启动 | 不改测试、不改验收项、不降标准 |
| 自评 ≥ 7 | 7，满足 | — |
| 连续未达通过 | 069 起连续未通过，按 `00:9.1` 应停下；用户 099 明确更正按 `00:248` 覆盖，卡点在决策与回复回显（D-099-1） | 发通过标记需用户拍板 Q / EQ 并逐轮闭环 |

## 7. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 99 号 spec 逐字 140 字节、四份原文逐行校验复读、E397 撤回、9 稿解码 SHA 全值逐页一致、9 稿零外链、真联网核实 5 个流程来源、13 条 `WIZARD_FLOW`、3 张补页、3 秒自动轮播、NE 定值不可切、窗口 800×490 / 最小化 / 关闭 / 不可缩放、GitHub 链接、内置公告、进度条三槽、6 组件 / 目录 / 逐字警告、lib `817 / 0`、42 守卫 0 FAIL、双向注入、CI 三 job、零新增第三方、`Cargo.*` / `vendor/` 零 diff、v1 7 符号不变、历史交付零改动、A145 远端补验、A202 / `00:248` 覆盖核、A211 / A164 分列、A244 合规复核、`00:230` 联网核实、A248 / A266 预检、A249 099 四件套、A268 G2/G3、`00:137` / `00:245` 显式核、099 占位符 0、099 提交与推送结果见补记 |
| 已失败 | E213–E401；035–047 历史格式缺失 |
| 未证实 | E362、EQ-01 ~ EQ-13（13 条）、4 项 Q-C、31 条历史 Q、2 项 `Planned`、093 的 5 条偏差、094 的 8 条规则与 10 条散落归位、095 的 13 条缺口、096 的 47 行骨架归位字段、9 稿逐帧动画与 GIF 导出字节级一致性、6 项低可信度转述、逐版本归属、B05 源仓库与许可、`11:242` 时长路径 |
| 未启动 | 真实网络 IO、DoH、浏览器授权、主 UX 页渲染绑定、子进程隔离、32 位 / MSVC / Win7 运行时、文件位置迁移执行、真实安装文件字节落盘、安装源与端点、卸载真实执行、9 稿逐帧动画一致性、真实图片像素调整与缩放、Studio 六动作、真实 `.litematic` / `.schem` 解析、真实 NBT 读取写回、vianbt 库引入、插件加载执行、二维码生成、地形探索、全屏地图、纹理导出、3D 旋转预览、皮肤下载、真实下载任务字节落盘、音乐播放、MC 百科站点接入、开服文档撰写、备份压缩包落盘 |
| 受阻 | 两个 user_doc URL 资源解析服务失败（不影响，外链以用户明写 URL 为准，9 稿沿用 097 副本）；远端 Git Data API 通道正常 |

独立验证仍「部分通过」，存在已失败 / 未证实 / 未启动项，不发通过标记。
