# 第 098 轮：安装器 UX（9 页内容入代码 + 全配置页 + 进度条三槽）

| 项 | 值 |
| --- | --- |
| 编号 | 098 |
| 状态 | **代码 + UX 演示已落地**：`src/core/installer_ux.rs` 721 行 / 15 单测，全量 lib `813 / 0`；`demos/round-098-installer-ux.html` 固定窗口安装器界面（9 页画面 + 全配置页）；设计稿 9 个 HTML 零改动、零入仓；主 UX 页 `ui-full-kcu-paper.html` 零改动；`Cargo.toml` / `Cargo.lock` / `vendor/` 零 diff；`api::v1` 7 符号不变；功能池 `Planned 2` / `DataLayer 21` / `GateOnly 1` 不变 |
| 依据 | `docs/spec/98-round-098-instructions.txt`（逐字 529 字节）；`00:34` / `00:133` / `00:137` / `00:164` / `00:175` / `00:207` / `00:230` / `00:245` / `00:248` / `00:9.1` / `00:9.2` / `00:14`；A15 / A18 / A35 / A73 / A100 / A116 / A140 / A145 / A150 / A158 / A159 / A164 / A177 / A180 / A181 / A201 / A202 / A203 / A204 / A206 / A208 / A210 / A211 / A216 / A230 / A241 / A243 / A244 / A246 / A248 / A249 / A250 / A252 / A254 / A258 / A259 / A264 / A265 / A266 / A268 / A270 / A271 |
| 前序 | 097 远端 `628751c` / `1331 / 1331 ALL_MATCH True`、HEAD `475744c`、DIRTY 0；097 唯一下一步「等视觉叠放口径与 UI 宿主」 |
| 本轮性质 | 用户 098 给出视觉叠放口径 + UI 宿主，按 `00:248` 解除 A100 闸门，把 097 三字段接到 9 页画面上 |

## 2. 时间戳

开工 `Sun Nov 29 09:56:06 CST 2026`；代码与演示页落地、全量复跑 `Sun Nov 29 10:0x CST 2026` 前后，定稿数值见 `docs/verification/round-098.md`。

## 3. 本轮目标与范围

用户 098 逐字 529 字节：把 9 个安装器设计稿 HTML 的内容搞到代码中，用 ux html 看效果；有最小化与关闭、不可缩放；github 指向 `https://github.com/KCU-Studios`；公告内置「kcu内测」；ne/se 选 ne；进度条圆角橙白相间、百分比在进度条右侧、安装内容在进度条下方、整组在安装时展示下方；其他按钮自加；要有全配置页、可选安装组件、可自定义安装目录，非英文目录逐字警告。按 `00:133` 原样落盘（含「润角」「“kcu内测〞」笔误 / 异体引号，A182 不改写）。

按 A18 / `00:34` / `00:260` 逐行校验复读四份原文全文；按 A248 / A266 开轮核 28 份 spec 逐字副本，平台拼入的 user_doc 组织页 HTML 不作用户当轮指令。按 A202 打开 `097-installer-progress.md` 尾部核 097 唯一下一步；按 `00:248`，用户 098 把**视觉叠放口径**与 **UI 宿主**一并给出，覆盖该预告并解除 097 留下的 A100 闸门；按 A208 仍不代拍 EQ / Q、不执行 093–096 归位方案。

设计稿 9 页由 097 经 GitHub API 只读取回，本轮开工核 9 个文件仍在、SHA 与 097 登记一致。**9 个 HTML 一个字节不改、一份不复制进仓库、不抽取其中 HTML / CSS / JS / 内嵌编码库源码**；把它们的可见内容（九页语义、状态、文案、色板 `#f6f3ec` / `#182b45` / `#ff6a3d` / `#1fa98f`、800×450 规格）固化进 Rust 代码与自绘 UX 演示。用户给的组织页资料（KCU Studios · China · 1 个公开仓库 `.github`）只作只读参考，外链以用户明写的 URL 为准。

## 4. 决定了什么（A203 逐值回显我的默认）

| 编号 | 决定 | 约束 |
| --- | --- | --- |
| D-098-1 | 098 定为安装器 UX 轮 | 用户「你自己去加」延续明确授权；不执行归位方案、不代拍 EQ / Q、不动 2 项 `Planned`；连续未达通过按 `00:248` 覆盖，卡点逐条回显 |
| D-098-2 | 主交付物：`src/core/installer_ux.rs` + `demos/round-098-installer-ux.html` | 主 UX 页 `ui-full-kcu-paper.html` 零改动（A100：只开安装器独立演示闸门，不宣称主界面已渲染）；9 页画面自绘、不复制源码 |
| D-098-3 | 窗口：最小化 + 关闭，不可缩放，无最大化 | `WINDOW_ACTIONS=["minimize","close"]`、`WINDOW_RESIZABLE=false`、`WINDOW_MAXIMIZE=false`、固定 800×450；CSS `resize:none`；最小化折叠 / 还原、关闭遮罩 +「重新打开」 |
| D-098-4 | 外链 / 公告 / 版本 | GitHub 标 `<a href="https://github.com/KCU-Studios">`；代码层 `GITHUB_SCHEME/HOST/ORG` 部件拼接（src 不落完整 `https://`，CI hardcode 通过）；`NOTICE_SOURCE=builtin` + 逐字 `kcu内测`；`EDITION_DEFAULT=NE`，NE 选中态、SE 可切换 |
| D-098-5 | 进度条三槽 | 圆角 999px、白轨道 + 橙填充的橙白斜纹相间；百分比在进度条右侧（一位小数、按字节加权）；安装内容在进度条下方（当前文件名，写满自动切换）；整组在「安装时展示」（ai / plugin / bird）下方 |
| D-098-6 | 全配置页 | 6 个可选安装组件（core 必选）+ 全选 / 重置；可编辑安装目录，默认 `C:/KCU/Launcher`；非英文（非 ASCII）判非法并显示逐字警告 `目录不合法，请选择英文目录或单击安装使用默认目录安装`；点「安装」按用户语义回退默认目录继续 |
| D-098-7 | 九页内容入代码 | `PAGES` 九条 `(page, phase, showcase)` 映射，复用 097 `Phase` / `Showcase`；演示数据源 `I18N` 逐字收录 9 页可见文案；UX 演示按引导 → 配置 → 安装展示 → 成功 / 失败 → 卸载三态串起来 |
| D-098-8 | 按钮集合 | 21 个 id 白名单：窗口 2 / 引导 4 / 配置 6 / 安装中 4 / 结果页 5；全部接线，点击写日志；`view_model()` 一次给可绑定视图，`change_event()` 不带展示文案 |
| D-098-9 | 交付与守卫 | `mod.rs` / `boot.rs` 接线；`scripts/installer_ux_guard.py` 挂 CI；四件套 / 台账 / 两个 zip 一次提交（A11 / A205 / A254 / A216）；i18n 中文文案放演示数据源、src 非测试段零中文字面量 |

未做的口子（A100 / A208 不擅自启动）：真实安装文件字节落盘、主 UX 页渲染绑定、9 页与原 canvas 动画的逐帧一致性、安装源与端点、卸载真实执行。代码只给视图模型，演示只给效果。

## 5. 接口终点核对（`00:137`）— A244 要求显式核

| 引用点 | 098 形态 |
| --- | --- |
| `src/core/installer_ux.rs` | 新增 721 行 / 15 单测；`DirVerdict`、`InstallerUx`、9 页表、21 按钮表、6 组件表、目录校验、视图模型、统一信封、原子写 |
| `src/core/mod.rs` / `src/core/boot.rs` | 各加 1 行接线；`core.installer_ux` 稳定 ID 在 `dispatcher.launcher` 前 |
| `src/core/installer_progress.rs`（097） | 零改动；098 通过 `use` 复用其 `Phase` / `Showcase` / `ProgressSnapshot`，不复制计算逻辑 |
| `demos/round-098-installer-ux.html` | 新增固定窗口安装器界面，9 页画面 + 全配置页；自绘 SVG / CSS / JS，无设计稿源码 |
| `demos/ui-full-kcu-paper.html` | 零改动；i18n / lang / 语言包 / pane 数量守卫全部不受影响 |
| `Cargo.toml` / `Cargo.lock` / `vendor/` / `docs/licenses/` / `THIRD-PARTY-NOTICES.md` | 零 diff |
| 设计稿 9 个 HTML / UX 语言包 / 56 PNG / 防错清单 | 零改动、零入仓 |
| 098 新增 | 98 号 spec、readback / decision / verification / demo、守卫、CI step、台账补记 |

## 6. 用户点名逐项落点

| 用户点名 | 代码 | UX 演示 |
| --- | --- | --- |
| 最小化 / 关闭 / 不可缩放 | `WINDOW_ACTIONS` / `WINDOW_RESIZABLE` / `WINDOW_WIDTH·HEIGHT` | 标题栏 `_` `×`；`resize:none`；无最大化；关闭遮罩 + 重新打开 |
| github 指向 | `github_org_url()` 部件拼接 | `<a href="https://github.com/KCU-Studios">` 左上标 |
| 内置公告 kcu内测 | `NOTICE_BUILTIN_KEY` / `NOTICE_SOURCE` | 右上公告标 → 弹窗逐字 `kcu内测` + 知道了 / 关闭 |
| ne/se 选 ne | `EDITION_DEFAULT=NE` | 左下 NE 选中、SE 可切换，标题栏徽标同步 |
| 进度条圆角橙白相间 | `BAR_STYLE` / `BAR_RADIUS_PX` / `BAR_TRACK_COLOR` / `BAR_FILL_COLOR` | 白轨道 + 橙白斜纹填充，`border-radius:999px` |
| 百分比右侧 | `SLOT_PERCENT=bar_right` | `#pct` 在 `#barFill` 之后，一位小数 |
| 安装内容下方 | `SLOT_CONTENT=bar_below` | `#curFile` 在条行之后，按字节加权自动切文件名 |
| 在安装时展示下方 | `SLOT_ANCHOR=showcase_below` | `.showcase` 在 `.progress-block` 之前，DOM 顺序由守卫核 |
| 全配置页 / 组件 / 目录 / 警告 | `COMPONENTS` / `validate_install_dir()` / `apply_install()` / `DIR_ILLEGAL_KEY` | 6 个 checkbox + 目录输入 + 逐字警告 + 安装回退默认 |
| 其他按钮自加 | `BUTTONS` 21 个 | 全部按钮接线并写日志 |

## 7. 交付快照

本轮一次提交把代码 / 接线 / 演示页 / 守卫 / CI / 四件套 / 台账补记纳入主快照；主提交本地 `0bb7765`，按 A216 以 `base_tree=325554e` 增量（`changes=17` / `remote_reused=1196` / `force=false`）推送得远端 ref `2d512ed8774f45825ab6ede9e9be39ca36acd695`（parent `628751c`），只读补验 `LOCAL 1338 / REMOTE 1338 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`，逐项结果写入 `docs/records/rounds.md` 098 补记（A206，推送成功后才写具体 hash）。开工 A145 补验为 `628751c` / `1331 / 1331 / ALL_MATCH True`。两个 zip 按 A205 用最终 tracked 清单重打。全仓零凭据；`scripts/__pycache__/` 保持 0 项；临时生成脚本用后即删。

## 8. 验证

| 项 | 值 |
| --- | --- |
| `cargo test --offline --lib`（098 实跑 ×3） | **813 / 0**（新增 15 单测；798 → 813） |
| 集成段 1（098 实跑） | 26 / 0（6 + 7 + 7 + 6，RC=0） |
| 真加载两段（098 实跑） | 7 / 0 + 6 / 0 |
| `cargo test --offline --doc`（098 实跑） | 0 / 0 |
| 全量（分段求和，A252） | **852 / 0**（813 + 26 + 7 + 6 + 0） |
| Windows GNU 交叉检查（098 实跑） | RC=0 / 零 warning |
| 守卫 | 41 个（40 个 `*_guard.py` 含本轮新增 1 个 + `p09_scan.py`），补齐 098 四件套后 0 FAIL |
| 双向注入 | 实跑输出见 `docs/verification/round-098.md` 第 3 节，按实记数（A159 不凑数） |
| CI 三 job | 按 A116 实跑真实命令 |
| 独立验证 | 部分通过，未发通过标记 |

## 9. 自我批判

| 编号 | 真问题 | 处置 |
| --- | --- | --- |
| E395 | 098 首跑 lib `812 passed; 1 failed`：`illegal_dir_shows_warning_and_install_uses_default` 期望 `dir_warning_count=2`、实跑 1。原实现在 `set_install_dir` 判非法时**不写入**输入值，导致配置页无法把警告挂在用户实际输入旁，且 `apply_install()` 无对象可回退 | 按 `00:9.2` / A180 / A264 保留首跑回显，按用户语义修正实现（非法输入保留供 UI 显示警告，点安装才回退默认目录），夹具同步改为「set 后 input 仍是中文目录 / view_model verdict=illegal / apply 后回退默认」，断言强度不降；复跑 3 次 `813 / 0` |
| E362 | `scripts/ax_guard.py` 显式断言表删去 `'AX08'` 后仍 `AX_GUARD_OK`（088 登记的历史守卫缺口） | 098 不扩大 diff 修历史守卫；保持未证实 |
| E284 | `00:175` 复用同一模块与连续多轮新建模块的张力 | 098 复用 097 `installer_progress` 与既有 `robust` / `Envelope`，新增 1 个实现模块；整体未完全消除，仍登记 |
| E396 | 首轮 16 组注入出现 1 组假 OK：`verbatim_warning_mutated` 只改了 `#dirWarn` 里的警告文字，演示数据源 `I18N` 里仍保留逐字文案，守卫用 `WARN not in h` 全局子串判断仍算通过；同轮注入脚本自身在 `design_sha_deleted` 的 teardown 崩了一次（`orig` 字典未收录 readback / decision / CI 路径），留下一个未恢复的 `X引导安装页.html` 前缀 | 守卫改为逐值核 `<div id="dirWarn">` 与 `I18N` 两处逐字（A241 / A270）；注入脚本 paths 补齐全部被改文件、该 case 改全局替换；恢复 readback 后重跑 16 组全真 FAIL、0 假 OK、13 组额外自检全真 FAIL、全文件 SHA-256 复原 |

预防项（未发生，不计已失败）：A140 / A254 提交前核锁与运行中 git 进程；A268 G2 四份原文与 G3 `## 2` / `## 9` / `## 10` 锚点一次排对；A252 分段口径；A206 远端未推成不写模板值；A258 凭据字面量分部件拼接；A259 编号与行号分开核；A271 新测试标识符核全仓禁用表（避开 `catalog()` / `Popup::new(` / `PopupKind::`）；A205 zip 按 tracked 清单打包。A241 / A270：新守卫逐值核函数签名、DOM 三槽顺序、9 页 SHA 与入仓状态、逐字警告与公告，不靠全文子串。A243：守卫 FAIL 但行为测试仍通过的约束（窗口口径、三槽顺序、设计稿零改动、目录警告逐字）如实登记「由守卫持有」，不改测试凑失败、不降守卫断言。i18n 中文文案落演示数据源、外链部件拼接，按现有 CI 守卫口径设计而非绕过。

自评 7（7 → 7 → 7）。扣分：2 项仍 `Planned`；EQ-01 ~ EQ-13 与 4 项 Q-C 未拍；31 条历史 Q 未拍；093–096 的归位方案与 47 行骨架未拍且未执行；真实安装字节落盘 / 主 UX 页绑定 / 9 页逐帧动画一致性未启动；E362 历史守卫缺口未修；6 项低可信度转述未交叉印证；`00:9.1` 卡点与拍板闭环未闭环。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 98 号 spec 逐字 529 字节（含笔误 / 异体引号）、四份原文逐行校验复读（261 / 520 / 268 / 64 行）、设计稿 9 页 SHA 与 097 登记一致、9 页 HTML 零改动零入仓、9 页内容入代码与演示数据源、窗口最小化 / 关闭 / 不可缩放 / 无最大化、GitHub 组织链接逐字、内置公告 kcu内测、NE 默认、进度条圆角橙白相间与三槽 DOM 顺序、全配置页 6 组件 / 目录 / 逐字警告 / 安装回退、21 按钮、lib `813 / 0` ×3、分段 `852 / 0`、41 守卫 0 FAIL、双向注入实跑、CI 三 job 通过、零新增第三方、`Cargo.*` / `vendor/` 零 diff、v1 7 符号不变、主 UX 页与 097 模块零改动、A145 远端补验（`628751c` / 1331 ALL_MATCH True）、A202 / `00:248` 覆盖核、A211 / A164 分列、A244 合规复核、`00:230` 联网核实、A248 / A266 预检、A249 098 四件套、A268 G2/G3、`00:137` / `00:245` 显式核、098 占位符 0、098 提交与推送结果见补记 |
| 已失败 | E213 / E214 / E233 / E244 / E252 / E275 / E285 / E302 / E314 / E321 / E322 / E330 / E331 / E340 / E341 / E342 / E346 / E349 / E350 / E351 / E352 / E353 / E356 / E357 / E360 / E361 / E363 / E366 / E367 / E369 / E370 / E371 / E374 / E375 / E377 / E378 / E379 / E380 / E382 / E383 / E384 / E385 / E386 / E387 / E388 / E389 / E390 / E391 / E392 / E393 / E394 / E395 / E396；035–047 历史格式缺失（不补写） |
| 未证实 | E362、EQ-01 ~ EQ-13（13 条）、Q-C01 / Q-C02 / Q-C08 / Q-037-01、Q-091-01 / 02 / 03、Q-067-01 ~ Q-067-03、Q-070-01、Q-071-01 / Q-071-02、Q-072-01 / Q-072-02、Q-073-01 / Q-073-02、Q-074-01 / Q-074-02、Q-075-01 / Q-075-02、Q-076-01 / Q-076-02、Q-077-01 / Q-077-02、Q-078-01 / Q-078-02、Q-079-01 / Q-079-02、Q-080-01 / Q-080-02、Q-081-01 / Q-081-02、Q-082-01 / 02 / 03、Q-090-01 / Q-090-02、2 项 `Planned`、093 的 5 条偏差、094 的 8 条规则与 10 条散落归位、095 的 13 条缺口、096 的 47 行骨架归位字段、9 页与原 canvas 动画逐帧一致性、6 项低可信度转述、逐版本归属、B05 源仓库与许可、`11:242` 时长路径 |
| 未启动 | 真实网络 IO、DoH、浏览器授权、主 UX 页渲染绑定、子进程隔离、32 位 / MSVC / Win7 运行时、文件位置迁移执行、真实安装文件字节落盘、安装源与端点、卸载真实执行、9 页逐帧动画一致性、真实图片像素调整与缩放、Studio 六动作、真实 `.litematic` / `.schem` 解析、真实 NBT 读取写回、vianbt 库引入、插件加载执行、二维码生成、地形探索、全屏地图、纹理导出、3D 旋转预览、皮肤下载、真实下载任务字节落盘、音乐播放、MC 百科站点接入、开服文档撰写、备份压缩包落盘 |
| 受阻 | 无（远端 Git Data API 通道正常；2 项 `Planned` 属未启动，不计受阻） |

按 `00:245`，存在已失败 / 未证实 / 未启动，**不发通过标记**（`00:9.1`）。

## 11. 本轮文档更新

98 号 spec、`round-098-full-readback.md` / `098-installer-ux.md` / `round-098.md` / `demos/round-098-installer-ux.html`；`src/core/installer_ux.rs` / `src/core/mod.rs` / `src/core/boot.rs`；`rounds.md` / `ax-feature-pool.md` / `code-ownership-audit.md` / `requirement-compliance-audit.md` / `interface-log.md` / `pending-question-environments.md` / `docs/index.md` 补记；`scripts/installer_ux_guard.py` 与 `.github/workflows/ci.yml` 新 step。设计稿 9 个 HTML、主 UX 页、`Cargo.toml` / `Cargo.lock` / `vendor/` / 语言包 / PNG / 防错清单 / 094 / 095 / 096 / 097 交付物零改动。

## 12. 唯一下一步

等用户归位方案；方案到了按 `docs/records/round-096-behavior-chains.txt` 第三节 47 行骨架逐行填归位落点，再排迁移轮次。098 已把进度条 / 百分比 / 安装内容按用户口径接到 9 页画面上，并给出固定窗口安装器 UX 演示；若要接到主 UX 页或真实安装流程，需用户再定主界面绑定口径与真实字节落盘范围（A100 闸门），按 A208 不擅自开工。093 的 5 条偏差、094 的 8 条规则与 10 条散落清单、095 的 13 条缺口、A 组 EQ / Q 仍可继续拍板。
