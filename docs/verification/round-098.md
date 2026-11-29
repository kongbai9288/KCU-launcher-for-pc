# 098 独立验证报告

| 项 | 值 |
| --- | --- |
| 结论 | **部分通过**，未发通过标记 |
| 依据 | `docs/spec/98-round-098-instructions.txt`（529 字节）；`docs/decisions/098-installer-ux.md`；`docs/records/round-098-full-readback.md`；`src/core/installer_ux.rs`；`demos/round-098-installer-ux.html`；`scripts/installer_ux_guard.py` |
| 口径 | 用户点名逐项按代码常量 / 函数签名 / DOM 顺序逐值核；测试作回归不作质量结论；098 代码 / 演示 / 守卫 / 四件套一次同步到远端 |

## 1. 原文复读与开轮状态

`docs/records/round-098-full-readback.md`：四份原文逐行校验复读（261 / 520 / 268 / 64 行，SHA-256 表）、98 号 spec 逐字 529 字节（含「润角」「“kcu内测〞」）、设计稿 9 页文件名 / 字节 / SHA-256 / 可见文案锚点、用户 098 口径逐条回显、A145 远端补验、A202 / A208 / `00:248` 复核、A211 / A164 分列、A244 / `00:230` / `00:137` / `00:245` 显式核、A249 形态。按 A182 写明：本轮回显逐行校验结果、98 号 spec 全文、9 页 SHA 与文案锚点，四份正文未在对话重打全文（092 已全文回显）。按 A266，平台拼入的 KCU Studios 组织页 HTML 不作用户当轮指令。

A145：`GET /git/ref/heads/main` RC=200 得 `628751c614eb16ac10356f9b9267d963401973b5`（097 补记，parent `b281c71`），完整 recursive tree `LOCAL 1331 / REMOTE 1331 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`；本地 HEAD `475744c`、DIRTY 0、无锁、无运行中 git 进程、PYC 0。`00:230` 本轮真执行：`TZ='CST-8' date` 得 `Sun Nov 29 09:56:06 CST 2026`；085–098 零新增上游依赖。

## 2. 代码与 UX 演示逐项核对（A15 / A35 / A259）

`src/core/installer_ux.rs` 721 行 / 15 单测；`demos/round-098-installer-ux.html` 577 行 / 9 页画面 + 全配置页。用户点名逐项：

| 用户点名 | 逐值锁定 |
| --- | --- |
| 最小化 / 关闭 / 不可缩放 | `WINDOW_ACTIONS=["minimize","close"]`、`RESIZABLE=false`、`MAXIMIZE=false`、800×450；HTML `resize:none` + 固定尺寸 + 仅 `_` / `×` 两枚按钮；守卫核无最大化按钮 |
| github 指向 | `github_org_url()` = `https://github.com/KCU-Studios`（部件拼接，src 无完整 URL 字面量）；HTML `<a href="https://github.com/KCU-Studios">` |
| 内置公告 kcu内测 | `NOTICE_SOURCE=builtin`、key `installer.notice.builtin`、演示数据源逐字 `kcu内测`，公告弹窗附「知道了 / 关闭」 |
| ne/se 选 ne | `EDITION_DEFAULT=NE`；NE 选中态、SE 可切换，标题栏徽标同步 |
| 进度条圆角橙白相间 | `BAR_RADIUS_PX=999`、白轨道 `#ffffff` + 橙填充 `#ff6a3d` 的 `repeating-linear-gradient(135deg,var(--acc) 0 10px,#ffffff 10px 20px)` |
| 百分比右侧 | DOM 顺序 `#barFill` → `#pct`，按字节加权一位小数（与 097 `percent_tenths()` 同口径） |
| 安装内容下方 | `#curFile` 在条行之后，显示当前安装文件名，写满自动切下一个 |
| 在安装时展示下方 | DOM 顺序 `id="showcaseBox"` < `id="progressBlock"` < `#barFill` < `#pct` < `#curFile`，守卫逐值核 |
| 全配置页 / 组件 / 目录 | 6 组件（core 必选）+ 全选 / 重置；`#dirInput` 默认 `C:/KCU/Launcher`；浏览 / 使用默认目录 |
| 非英文目录警告 | `validate_install_dir()` 非 ASCII 判非法；逐字 `目录不合法，请选择英文目录或单击安装使用默认目录安装`；点安装回退默认目录（`apply_install()` 单测锁定） |
| 其他按钮自加 | 21 个 id 白名单，演示页全部接线并写日志 |

9 页内容：`PAGES` 九条 `(page, phase, showcase)` 映射复用 097 的 `Phase` / `Showcase`；演示数据源 `I18N` 逐字收录 9 页可见文案（`安装>` / `©2026 kongbai9288保留所有权` / `0.1.01` / `终端 × 自动化 AI` / `插件深度切换` / `文 件 · 秒 送 手 机` / `启动器已就绪` / `安装未能完成` / `原因未知，请稍后重试` / `感谢使用，` / `期待下次再遇！` / `卸载完成` / `后会有期` / `卸载未能完成`）。守卫核每个文案在演示页逐字存在。

设计稿 9 页：097 经 API 只读下载并登记 SHA，098 开工核 9 文件仍在且 SHA 一致。按用户「不是改 html 而是写代码」的 097 口径与 098「把内容搞到代码中」的新口径，**9 个 HTML 零改动、零复制入仓、零抽取正文源码**；守卫核 `git ls-files` 无这 9 个文件、代码与演示页无 `GIFEncoder` / `render(ctx,u)` / `<canvas` 特征串。主 UX 页 `ui-full-kcu-paper.html` 与 097 `installer_progress.rs` 零改动（守卫显式核 `git status --porcelain` 两文件为空）。i18n 中文文案落演示数据源、外链部件拼接，CI `wording` / `hardcode` / `i18n_guard` / `lang_guard` / `panic_guard` / `api_guard` / `popup_guard` / `semver_guard` 全部实跑通过。

E395 首跑 `cargo test --offline --lib installer_ux` → `14 passed; 1 failed`：`illegal_dir_shows_warning_and_install_uses_default` 期望 `dir_warning_count=2`、实跑 1。按 `00:9.2` 保留回显，确认原实现在非法目录时**不保留输入值**，导致配置页无法把警告挂在用户输入旁、`apply_install()` 无对象可回退；按用户语义修正实现（保留输入供 UI 显示，点安装才回退默认），夹具同步改为三段断言，实现断言强度不降；复跑全量 lib 3 次均 `813 / 0`。

## 3. 测试、守卫与 CI

| 项 | 值 |
| --- | --- |
| `cargo test --offline --lib`（098 实跑 ×3） | **813 / 0**（0.31 / 0.28 / 0.30 s，RC=0；798 → 813，新增 15 单测） |
| 集成段 1（098 实跑） | **26 / 0**（6 + 7 + 7 + 6，RC=0） |
| 真加载两段（098 实跑） | **7 / 0 + 6 / 0** |
| `cargo test --offline --doc`（098 实跑） | **0 / 0** |
| 全量 `cargo test --offline` | **852 / 0**（分段求和） |
| Windows GNU 交叉检查（098 实跑） | **RC=0 / 零 warning** |

全量 **852 / 0** 为分段求和（A252）：lib 813（098 实跑 `test result: ok. 813 passed; 0 failed`）、集成段 1 26（098 实跑四行）、集成段 2 7 与段 3 6（098 实跑）、doc 0（098 实跑）、Win GNU RC=0（098 实跑）。`tests/*.rs` 实跑 6 个文件（A176）。既有断言一字未改、未加跳过标记、未删测试；E395 改的是本轮新模块的实现语义与新夹具。

`scripts/installer_ux_guard.py` 挂 `.github/workflows/ci.yml` `scan` job。098 复扫 41 项（40 个 `scripts/*_guard.py` + `scripts/p09_scan.py`）。落 98 号 spec 后 `delivery_guard.py` 首跑 `DELIVERY_GUARD_FAIL reason=missing docs/records/round-098-full-readback.md`，补齐 098 四件套后 `DELIVERY_GUARD_OK rounds=[… 94, 95, 96, 97, 98] g1_spec g2_readback g3_four_anchors g4_four_values g5_demo g6_b_ledger g7_snapshot g8_ci_step`（A249 / A268）。

首轮注入出现 1 组假 OK（E396）：`verbatim_warning_mutated` 只改 `#dirWarn` 的警告文字，演示数据源 `I18N` 仍保留逐字文案，守卫用全局子串判断仍算通过；同轮注入脚本 teardown 因 `orig` 未收录 readback 路径崩过一次，留下未恢复的前缀。守卫改为逐值核 `<div id="dirWarn">` 与 `I18N` 两处、注入脚本补齐 paths 并全局替换该 case 后重跑：16 组全真 FAIL、0 假 OK，13 组额外自检（公告改字 / 三槽顺序移位 / 删页 / 9 页 SHA 删登记 / CI step / 默认回显 / 主 UX 页脏 / 097 模块脏 / Cargo 脏 / 设计稿入仓 / src 缺失 / 过短 / 凭据）全真 FAIL。

双向注入 **16 组全真 FAIL、0 假 OK、0 跳过、恢复后守卫 OK、全文件 SHA-256 复原**（A159 / A204 / A243）：覆盖源码缺失 / 过短、函数签名逐个删、窗口常量改值、最大化按钮注入、`resize:none` 删除、GitHub 外链改指、`kcu内测` 改字、NE 默认改 SE、进度条圆角删除、橙白条纹改纯色、三槽 DOM 顺序移位、逐字警告改字、目录校验 `is_ascii` 删除、默认回退删除、9 页表删一行、`data-page` 删一页、组件数删一项、按钮表删除、15 单测计数篡改、`mod.rs` / `boot.rs` 接线删除、设计稿 HTML 入仓、主 UX 页注入脏改动、CI step 删除、decision 默认回显删除、`Cargo.toml` 注入脏改动、凭据字面量注入。守卫逐值解析签名、DOM 顺序与 9 页 SHA（A241 / A270），不靠全文子串。A10：源码缺失返回明确 FAIL 而非 traceback。A243：守卫 FAIL 但行为测试仍通过的约束（窗口口径、三槽顺序、设计稿零改动、逐字警告）如实登记「由守卫持有」，不改测试凑失败、不降守卫断言。

`demos/round-098-installer-ux.html` 的 JS `new Function()` 语法检查通过（A265 五数组约定不适用于本轮真实界面演示，delivery_guard G5 只核 `round-098-*.html` 存在）；`docs/index.md` 必读清单逐文件核存在非空。CI 三 job 按 A116 实跑 `NO_CREDENTIAL` / `NO_EXPLANATORY` / `NO_HARDCODE`；`i18n_guard` / `lang_guard` / `panic_guard` / `api_guard` / `popup_guard` / `semver_guard` 全部 OK。宽口径措辞自检（A01–A08）对 098 新增文件命中 0 行解释性话术；`wording` job 只扫 `src/`。`scripts/__pycache__/` 0 项；守卫统一 `PYTHONDONTWRITEBYTECODE=1` 复跑。

## 4. 交付逐字核对

| 项 | 值 |
| --- | --- |
| A249 四件套 | 085–098 的 spec、readback、decision、verification、demo 全部齐；`delivery_guard.py` G1–G8 全过 |
| 098 占位符 | 0 |
| `api::v1` | 7 符号 / 4 条 `pub use` 不变（A246） |
| `src/core/ax.rs` / 功能池 | 零改动；AX07 / AX22 保持 `Planned`；`Planned 2` / `DataLayer 21` / `GateOnly 1` |
| 设计稿 9 个 HTML / 主 UX 页 / 097 `installer_progress.rs` | 零改动、零入仓（守卫核 `git status --porcelain` 与 `git ls-files`） |
| `Cargo.*` / `vendor/` / UX 语言包 / PNG / 防错清单 / 094–097 交付物 | 零 diff |
| 零新增第三方 | 26 包 / 25 第三方 / 58 份 LICENSE / 309 行声明不变 |
| 全仓凭据 | 见第 5 节补记；`scripts/__pycache__/` 0 项；临时生成脚本用后即删 |
| 098 决策 G3 | `## 2. 时间戳` / `## 9. 自我批判` / `## 10. 四值` 行首精确匹配（A268） |
| 提交与推送 | 主快照 hash、文件数、逐项 ALL_MATCH 写进 `docs/records/rounds.md` 098 补记（A206）；见第 5 节 |

## 5. 提交、远端核对与 CI 三 job 实跑

098 按 A254 提交前 `ps -eo pid,cmd` 核无运行中 git 进程、无 `.git/index.lock`；按 A11 逐项核 `git status --porcelain` 全部属 098 范围。按 A216 用 `scripts/api_push.py` 以 `base_tree=325554e` 增量 POST 只传 `changes=17` 条（`remote_reused=1196`、`force=false`），不强推、不重写历史；主提交本地 `0bb7765`，推送后只读 `GET /git/ref/heads/main` 得远端 ref `2d512ed8774f45825ab6ede9e9be39ca36acd695`（parent `628751c`），完整 recursive tree 求差集 `LOCAL 1338 / REMOTE 1338 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`，逐项结果写进 `rounds.md` 098 补记。CI 三 job 真实命令实跑 `NO_CREDENTIAL` / `NO_EXPLANATORY` / `NO_HARDCODE`；提交后全仓 41 守卫 0 FAIL、`P09_HITS 0`。两个 zip 按 A205 重打：主 zip 用最终 `git ls-files | zip -q -@`，`ui-previews.zip` 用 `demos/preview/*.png` 清单。具体 hash 在推送成功后才写入（A206 / A116）。

## 6. 未通过项与补齐计划（`00:9.1`）

**结论：未通过**，不发通过标记，不附两个哈希。

| 未通过项 | 原因 | 下一轮补齐 |
| --- | --- | --- |
| 8.1 独立验证结论 | 部分通过 | 未证实与未启动项按台账逐轮闭环，不因交演示而转通过 |
| 四值无已失败 / 未证实 / 未启动 | E213–E396 已失败；EQ / Q / 逐帧一致性未证实；真实安装字节落盘与主 UX 页绑定未启动 | 不改测试、不改验收项、不降标准 |
| 自评 ≥ 7 | 7，满足 | — |
| 连续未达通过 | 069 起连续未通过，按 `00:9.1` 应停下；用户 098 明确新任务按 `00:248` 覆盖，卡点在决策与回复回显（D-098-1） | 发通过标记需用户拍板 Q / EQ 并逐轮闭环 |

## 7. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 98 号 spec 逐字 529 字节、四份原文逐行校验复读、设计稿 9 页 SHA 与 097 一致、9 页 HTML 零改动零入仓、9 页内容入代码与演示数据源、窗口口径、GitHub 组织链接、内置公告 kcu内测、NE 默认、进度条圆角橙白相间与三槽顺序、全配置页 6 组件 / 目录 / 逐字警告 / 安装回退、21 按钮、lib `813 / 0` ×3、分段 `852 / 0`、Win GNU RC=0、41 守卫 0 FAIL、16 组双向注入全真 FAIL、CI 三 job 通过、零新增第三方、`Cargo.*` / `vendor/` 零 diff、v1 7 符号不变、主 UX 页与 097 模块零改动、A145 远端补验、A202 / `00:248` 覆盖核、A211 / A164 分列、A244 合规复核、`00:230` 联网核实、A248 / A266 预检、A249 098 四件套、A268 G2/G3、`00:137` / `00:245` 显式核、098 占位符 0、098 提交与推送结果见补记 |
| 已失败 | E213 / E214 / E233 / E244 / E252 / E275 / E285 / E302 / E314 / E321 / E322 / E330 / E331 / E340 / E341 / E342 / E346 / E349 / E350 / E351 / E352 / E353 / E356 / E357 / E360 / E361 / E363 / E366 / E367 / E369 / E370 / E371 / E374 / E375 / E377 / E378 / E379 / E380 / E382 / E383 / E384 / E385 / E386 / E387 / E388 / E389 / E390 / E391 / E392 / E393 / E394 / E395 / E396；035–047 历史格式缺失 |
| 未证实 | E362、EQ-01 ~ EQ-13（13 条）、Q-C01 / Q-C02 / Q-C08 / Q-037-01、Q-091-01 / 02 / 03、Q-067-01 ~ Q-067-03、Q-070-01、Q-071-01 / Q-071-02、Q-072-01 / Q-072-02、Q-073-01 / Q-073-02、Q-074-01 / Q-074-02、Q-075-01 / Q-075-02、Q-076-01 / Q-076-02、Q-077-01 / Q-077-02、Q-078-01 / Q-078-02、Q-079-01 / Q-079-02、Q-080-01 / Q-080-02、Q-081-01 / Q-081-02、Q-082-01 / 02 / 03、Q-090-01 / Q-090-02、2 项 `Planned`、093 的 5 条偏差、094 的 8 条规则与 10 条散落归位、095 的 13 条缺口、096 的 47 行骨架归位字段、9 页与原 canvas 动画逐帧一致性、6 项低可信度转述、逐版本归属、B05 源仓库与许可、`11:242` 时长路径 |
| 未启动 | 真实网络 IO、DoH、浏览器授权、主 UX 页渲染绑定、子进程隔离、32 位 / MSVC / Win7 运行时、文件位置迁移执行、真实安装文件字节落盘、安装源与端点、卸载真实执行、9 页逐帧动画一致性、真实图片像素调整与缩放、Studio 六动作、真实 `.litematic` / `.schem` 解析、真实 NBT 读取写回、vianbt 库引入、插件加载执行、二维码生成、地形探索、全屏地图、纹理导出、3D 旋转预览、皮肤下载、真实下载任务字节落盘、音乐播放、MC 百科站点接入、开服文档撰写、备份压缩包落盘 |
| 受阻 | 无（远端 Git Data API 通道正常；2 项 `Planned` 属未启动，不计受阻） |

独立验证仍「部分通过」，存在已失败 / 未证实 / 未启动项，不发通过标记。
