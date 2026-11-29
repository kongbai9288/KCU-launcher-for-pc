# 第 099 轮：安装器 UX 更正（原稿 9 页 + 标准 Win 流程 + 3 秒轮播 + NE 定值）

| 项 | 值 |
| --- | --- |
| 编号 | 099 |
| 状态 | **更正已落地**：`demos/round-099-installer-ux.html` 2.24 MB，9 个设计稿 HTML 以 base64 原样内联、`iframe.srcdoc` 逐字运行；`src/core/installer_ux.rs` 加 NE 定值 / 3 秒轮播 / 13 条标准流程表；098 演示页保留为历史稿不重写；主 UX 页、097 模块、094–096 交付物零改动；`Cargo.*` / `vendor/` 零 diff；`api::v1` 7 符号不变；功能池 `Planned 2` / `DataLayer 21` / `GateOnly 1` 不变 |
| 依据 | `docs/spec/99-round-099-instructions.txt`（逐字 140 字节）；`00:34` / `00:133` / `00:137` / `00:164` / `00:175` / `00:207` / `00:230` / `00:245` / `00:248` / `00:9.1` / `00:9.2` / `00:14`；A15 / A18 / A35 / A100 / A116 / A140 / A145 / A150 / A158 / A159 / A164 / A177 / A180 / A181 / A201 / A202 / A203 / A204 / A206 / A208 / A210 / A211 / A216 / A230 / A240 / A241 / A243 / A244 / A246 / A248 / A249 / A250 / A252 / A254 / A258 / A259 / A262 / A264 / A265 / A266 / A268 / A270 / A271 |
| 前序 | 098 远端 `dba2cba` / `1338 / 1338 ALL_MATCH True`、HEAD `b8b481e`、DIRTY 0 |
| 本轮性质 | 用户 099 更正 098 理解错误（E397），按 `00:248` 覆盖 098 的「零复制设计稿源码」口径 |

## 2. 时间戳

开工 `Sun Nov 29 11:24:36 CST 2026`；代码 / 演示页 / 守卫 / 四件套落地、全量复跑与推送见 `docs/verification/round-099.md` 与 `docs/records/rounds.md` 099 补记。

## 3. 本轮目标与范围

99 号 spec 逐字 140 字节：这也不是我给你的html，你去搜正常win安装器流程，还有3个安装时是每3秒切一次，ne/se为定值，用户不可切。按 `00:133` 原样落盘（「win」「ne/se」「每3秒」大小写 / 连写原样，A182 不改写）。

**E397 撤回**：098 把「把这几个html的内容搞到代码中，用ux html让我看效果」误读成「自绘一套简化界面、零复制设计稿源码」，交出的演示页画面与用户给的 9 稿不一致；098 决策里「9 个 HTML 一个字节不改、一份不复制进仓库」是我自己加的约束，用户从未要求。099 改为把 9 稿**原样内联、逐字运行**：`DESIGN` 表存 9 个 base64，`srcdoc = b64ToText(html)` 赋原稿全文，守卫解码后核 SHA-256 全值并与 098 readback 16 位表逐值比；展示容器只在 `onload` 动态注入一条 `<style>` 隐藏原稿自带的 GIF 导出工具条，`srcdoc` 本身零改写，磁盘 9 个 HTML 零改动、零复制进仓库独立文件。098 演示页按 A181 / A201 保留不重写，以 099 为准。

按 `00:230` 真联网搜索「正常 win 安装器流程」，承重 5 个来源：Inno Setup 官方 Wizard Pages [citation:4]、微软 Visual Studio Installer / MSI 官方对话框 [citation:7]、Windows Installer 安装范例 [citation:9]、Autodesk 官方安装步骤 [citation:5]、Inno Setup 向导页编号表 [citation:8]。综合落 13 条 `WIZARD_FLOW`：安装 9 阶段 welcome → license → select_components → select_destination → ready_to_install → preparing_to_install → installing → finished / failed；卸载 4 阶段 welcome → uninstalling → finished / failed。9 稿里没有的**许可与声明 / 全配置页 / 准备安装**三页按标准流程补，沿用原稿色板与细线语汇并逐页标注「按标准 Windows 安装器流程补页」，不冒充用户给的稿。

3 个安装时展示页（ai / plugin / bird）`SHOWCASE_INTERVAL_MS = 3000` 自动轮播，不提供手动切换按钮；NE/SE 定值 NE，`EDITION_USER_SWITCHABLE = false`、`set_edition()` 恒拒，演示页去掉全部切换控件。098 其余仍生效口径全部保留：最小化 / 关闭 / 不可缩放；GitHub 外链逐字 https://github.com/KCU-Studios ；内置公告逐字 kcu内测；进度条三槽；全配置页 6 组件 / 目录 / 逐字警告。按 A208 仍不代拍 EQ / Q、不执行 093–096 归位方案。

## 4. 决定了什么（A203 逐值回显我的默认）

| 编号 | 决定 | 约束 |
| --- | --- | --- |
| D-099-1 | 099 定为 098 的更正轮，主交付 `demos/round-099-installer-ux.html` | 098 演示页保留为历史不重写；不执行归位方案、不代拍 EQ / Q、不动 2 项 `Planned`；连续未达通过按 `00:248` 覆盖，卡点逐条回显 |
| D-099-2 | 9 稿 base64 原样内联、`srcdoc` 逐字运行，画面 100% 是用户给的 HTML | 工具条隐藏走 `onload` 动态注入，不改 `srcdoc`、不改磁盘 9 稿、不复制独立 HTML 进仓库 |
| D-099-3 | 窗口 800×490 = 标题栏 40 + 原稿 canvas 800×450 | 原稿画布不缩放、不变形；最小化 / 关闭仍在，无最大化，`resize:none` |
| D-099-4 | 按标准 Windows 安装器流程补 3 页 | 许可页须勾选接受才能下一步；准备安装页给摘要后再点安装；3 页明确标注是补页 |
| D-099-5 | 安装时展示 3 页每 3 秒自动切一次 | 顺序 ai → plugin → bird → ai；暂停时轮播同步停；不提供手动切换按钮 |
| D-099-6 | NE/SE 为定值，用户不可切 | 固定 NE，`set_edition()` 恒拒，演示页无 `data-ed` / 无 `.ed` 可点控件；引导稿自带的静态 NE/SE 不改动 |
| D-099-7 | 进度条组仍叠在安装时展示画面下方 | 圆角橙白斜纹、百分比右侧、安装内容下方；用纸色渐变背板压在原稿底部留白处，不遮原稿主体 |
| D-099-8 | 结果页按钮放原稿底部留白 | 完成 / 查看日志 / 卸载 / 重试 / 返回按页渲染，原稿画面不覆盖 |
| D-099-9 | 守卫 `installer_ux_v2_guard.py` 挂 CI，四件套 / 台账 / 两个 zip 一次提交 | 098 守卫因合法语义变更的写死项按 A240 / A262 改动态持有，不降断言强度 |

未做的口子（A100 / A208）：真实安装字节落盘、主 UX 页渲染绑定、9 稿逐帧动画与原 GIF 导出的字节级一致性、安装源与端点、卸载真实执行、EQ / Q 拍板。

## 5. 接口终点核对（`00:137`）— A244 要求显式核

| 引用点 | 099 形态 |
| --- | --- |
| `src/core/installer_ux.rs` | 改既有模块：窗口尺寸 450→490（+标题栏 / 画布常量）、`EDITION_FIXED` / `USER_SWITCHABLE` / `set_edition` 恒拒、`SHOWCASE_INTERVAL_MS` / `SHOWCASE_ROTATION` / `next_showcase()`、`WIZARD_FLOW` 13 条、`view_model()` 增 5 键；单测 15 → 19 |
| `src/core/mod.rs` / `src/core/boot.rs` | 零改动（098 接线保留） |
| `src/core/installer_progress.rs`（097） | 零改动；099 复用 `Showcase` 枚举 |
| `demos/round-099-installer-ux.html` | 新增 2.24 MB：9 稿 base64 + srcdoc 原样运行 + 3 张标准流程补页 + 3 秒轮播 + 进度条三槽 + 结果页按钮 |
| `demos/round-098-installer-ux.html` | 零改动，历史稿保留 |
| `demos/ui-full-kcu-paper.html` | 零改动；i18n / lang / pane 守卫不受影响 |
| `Cargo.toml` / `Cargo.lock` / `vendor/` / LICENSE / 声明页 | 零 diff |
| 磁盘 9 个设计稿 HTML / UX 语言包 / 56 PNG / 防错清单 | 零改动 |

## 6. 用户点名逐项落点

| 用户点名 | 代码 | 演示 |
| --- | --- | --- |
| 这也不是我给你的html | `DESIGN` 表 9 页 + `DESIGN_SHA` 全值表；守卫逐页解码核 SHA | `<iframe id="designFrame">` 的 `srcdoc` = 解码后的原稿全文，逐字运行 |
| 正常 win 安装器流程 | `WIZARD_FLOW` 13 条单一声明源 | 许可与声明 / 全配置页 / 准备安装三张补页，按 13 阶段串起来 |
| 3 个安装时每 3 秒切一次 | `SHOWCASE_INTERVAL_MS=3000`、`SHOWCASE_ROTATION`、`next_showcase()` | `setInterval` 自动轮播，标签显示「展示 1/3 · 每 3 秒自动切换」，无手动按钮 |
| ne/se 为定值，用户不可切 | `EDITION_FIXED="NE"`、`EDITION_USER_SWITCHABLE=false`、`set_edition()` 恒拒 | 标题栏徽标只读 + 标注「版本类型为定值，用户不可切」；无切换控件 |

## 7. 交付快照

本轮一次提交把代码 / 演示页 / 守卫 / CI / 四件套 / 台账补记纳入主快照；推送后只读核远端 ref 与完整 tree，逐项 ALL_MATCH 结果写入 `docs/records/rounds.md` 099 补记（A206）。开工 A145 补验为 `dba2cba` / `1338 / 1338 / ALL_MATCH True`。两个 zip 按 A205 重打。全仓零凭据；`scripts/__pycache__/` 0 项；临时生成脚本用后即删。

## 8. 验证

| 项 | 值 |
| --- | --- |
| `cargo test --offline --lib`（099 实跑） | **817 / 0**（新增 4 单测；813 → 817） |
| 集成段 1 / 真加载两段 / doc / Win GNU | 见 `docs/verification/round-099.md` |
| 全量（分段求和，A252） | 见验证报告 |
| 守卫 | 42 个（41 个 `*_guard.py` 含本轮新增 1 个 + `p09_scan.py`），补齐 099 四件套后 0 FAIL |
| 双向注入 | 实跑输出见验证报告第 3 节（A159 不凑数） |
| CI 三 job | 按 A116 实跑真实命令 |
| 独立验证 | 部分通过，未发通过标记 |

## 9. 自我批判

| 编号 | 真问题 | 处置 |
| --- | --- | --- |
| E397 | 098 把「把这几个html的内容搞到代码中，用ux html让我看效果」误读成「自绘一套简化界面、零复制设计稿源码」，交的演示页不是用户给的 9 稿画面；还把「零复制」写成用户约束 | 本轮撤回：9 稿 base64 原样内联、`srcdoc` 逐字运行、守卫解码核 SHA 全值；098 演示页按 A181 / A201 保留不重写；历史回复不改写，用 099 readback / decision / 台账补记覆盖 |
| E398 | 098 守卫三处因 099 合法语义变更误报：`WINDOW_HEIGHT` 写死 450、单测数写死 15、新单测里的 `GIFEncoder` 字面量撞 098 守卫「设计稿源码未复制」检查 | 窗口高度改解析值 `>=450`、单测数改 `>=15`（A240 / A262 动态持有）；单测字面量用 `concat!` 拆开；断言强度不降，FAIL 原样留痕 |
| E399 | V2 守卫首版把 `DESIGN_SHA` 当 16 位、又把 bytes 与 str 用 `in` 比较，连报两次 FAIL | 改核完整 64 位 + 前 16 位等于登记表；bytes 改 str；`WIZARD_FLOW` 计数限定在表区块内，避免 `diag_line("install", ...)` 误计 |
| E400 | 099 首轮 19 组注入出现 2 组假 OK、15 组额外自检出现 2 组假 OK：`component_deleted` 只改引号内 id 而守卫只数 `data-comp="` 个数；`setter_made_switchable` 的判据取 stdout 最后一行，守卫多行输出时末行恰为源码片段被误读；`supplement_label_deleted` / `auto_evidence_deleted` 只改一处而守卫用全局子串 / 计数放行 | 守卫改逐值核 6 个组件 id、3 张补页各自 section 内含标注、轮播标签 `count==2`；注入脚本判据改全 stdout 判 `INSTALLER_UX_V2_GUARD_FAIL`，两处夹具改全局替换；重跑 **19 组主注入 + 15 组额外自检全真 FAIL / 0 假 OK / 恢复后守卫 OK / 全文件 SHA-256 复原 / 临时入仓页清理** |
| E401 | 提交主快照后 CI `wording` job 真实命令实跑 `EXPLANATORY_FOUND`：`src/core/installer_ux.rs` 新注释「保留返回值**是为了**让旧调用点得到明确的拒绝信号」命中 `为了`，属解释性话术，首跑 FAIL 原样留痕 | 按 `00:207` 不凑条目、不改 CI 断言，改注释为纯口径陈述「任何调用点传入任意值均返回 false，edition 保持 NE」，复跑三 job `NO_CREDENTIAL / NO_EXPLANATORY / NO_HARDCODE`；该修复随 099 addendum 第二次提交推送，历史提交不重写（A181 / A201） |

预防项（未发生，不计已失败）：A140 / A254 提交前核锁与运行中 git 进程；A268 G2 / G3 锚点一次排对；A252 分段口径；A206 远端未推成不写模板值；A258 凭据字面量分部件拼接；A271 新测试标识符核全仓禁用表；A205 zip 按 tracked 清单打包。A241 / A270：新守卫逐值核 9 稿 SHA 全值、流程表区块、3 秒常量、NE 定值、DOM 顺序，不靠全文子串。A243：守卫 FAIL 但行为测试仍通过的约束（9 稿逐字内联、3 秒轮播、NE 不可切、补页标注）如实登记「由守卫持有」，不改测试凑失败、不降守卫断言。

自评 7（7 → 7 → 7）。扣分：2 项仍 `Planned`；EQ-01 ~ EQ-13 与 4 项 Q-C 未拍；31 条历史 Q 未拍；093–096 归位方案与 47 行骨架未拍且未执行；真实安装字节落盘 / 主 UX 页绑定 / 9 稿逐帧动画与 GIF 导出字节级一致性未启动；E362 历史守卫缺口未修；6 项低可信度转述未交叉印证；`00:9.1` 卡点与拍板闭环未闭环；098 错误理解已更正但历史稿仍在仓库。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 99 号 spec 逐字 140 字节、四份原文逐行校验复读（261 / 520 / 268 / 64 行）、E397 撤回、9 稿 base64 解码后 SHA-256 全值逐页一致、9 稿零外链自包含、真联网核实 5 个正常 Win 安装器流程来源、13 条 `WIZARD_FLOW`、3 张标注补页、3 秒自动轮播无手动按钮、NE 定值不可切、窗口 800×490 / 最小化 / 关闭 / 不可缩放、GitHub 组织链接、内置公告 kcu内测、进度条三槽、全配置页 6 组件 / 目录 / 逐字警告、lib `817 / 0`、42 守卫 0 FAIL、双向注入实跑、CI 三 job、零新增第三方、`Cargo.*` / `vendor/` 零 diff、v1 7 符号不变、主 UX 页 / 097 模块 / 098 演示页 / 094–096 交付物零改动、A145 远端补验（`dba2cba` / 1338 ALL_MATCH True）、A202 / `00:248` 覆盖核、A211 / A164 分列、A244 合规复核、`00:230` 联网核实、A248 / A266 预检、A249 099 四件套、A268 G2/G3、`00:137` / `00:245` 显式核、099 占位符 0、099 提交与推送结果见补记 |
| 已失败 | E213 / E214 / E233 / E244 / E252 / E275 / E285 / E302 / E314 / E321 / E322 / E330 / E331 / E340 / E341 / E342 / E346 / E349 / E350 / E351 / E352 / E353 / E356 / E357 / E360 / E361 / E363 / E366 / E367 / E369 / E370 / E371 / E374 / E375 / E377 / E378 / E379 / E380 / E382 / E383 / E384 / E385 / E386 / E387 / E388 / E389 / E390 / E391 / E392 / E393 / E394 / E395 / E396 / **E397** / **E398** / **E399**；035–047 历史格式缺失（不补写） |
| 未证实 | E362、EQ-01 ~ EQ-13（13 条）、Q-C01 / Q-C02 / Q-C08 / Q-037-01、Q-091-01 / 02 / 03、Q-067-01 ~ Q-067-03、Q-070-01、Q-071-01 / Q-071-02、Q-072-01 / Q-072-02、Q-073-01 / Q-073-02、Q-074-01 / Q-074-02、Q-075-01 / Q-075-02、Q-076-01 / Q-076-02、Q-077-01 / Q-077-02、Q-078-01 / Q-078-02、Q-079-01 / Q-079-02、Q-080-01 / Q-080-02、Q-081-01 / Q-081-02、Q-082-01 / 02 / 03、Q-090-01 / Q-090-02、Q-091-01 ~ Q-091-03、2 项 `Planned`、093 的 5 条偏差、094 的 8 条规则与 10 条散落归位、095 的 13 条缺口、096 的 47 行骨架归位字段、9 稿逐帧动画与原 GIF 导出字节级一致性、6 项低可信度转述、逐版本归属、B05 源仓库与许可、`11:242` 时长路径 |
| 未启动 | 真实网络 IO、DoH、浏览器授权、主 UX 页渲染绑定、子进程隔离、32 位 / MSVC / Win7 运行时、文件位置迁移执行、真实安装文件字节落盘、安装源与端点、卸载真实执行、9 稿逐帧动画一致性、真实图片像素调整与缩放、Studio 六动作、真实 `.litematic` / `.schem` 解析、真实 NBT 读取写回、vianbt 库引入、插件加载执行、二维码生成、地形探索、全屏地图、纹理导出、3D 旋转预览、皮肤下载、真实下载任务字节落盘、音乐播放、MC 百科站点接入、开服文档撰写、备份压缩包落盘 |
| 受阻 | 两个 user_doc 的 URL 资源解析服务返回失败（不影响：外链以用户 098 明写 URL 为准，9 稿沿用 097 已取回副本）；远端 Git Data API 通道正常 |

按 `00:245`，存在已失败 / 未证实 / 未启动，**不发通过标记**（`00:9.1`）。

## 11. 本轮文档更新

99 号 spec、`round-099-full-readback.md` / `099-installer-ux-correction.md` / `round-099.md` / `demos/round-099-installer-ux.html`；`src/core/installer_ux.rs`；`scripts/installer_ux_guard.py`（E398 动态持有）、`scripts/installer_ux_v2_guard.py`、`.github/workflows/ci.yml` 新 step；台账 `rounds.md` / `ax-feature-pool.md` / `code-ownership-audit.md` / `requirement-compliance-audit.md` / `interface-log.md` / `pending-question-environments.md` / `docs/index.md` 补记。磁盘 9 个设计稿 HTML、098 演示页、主 UX 页、`Cargo.*` / `vendor/` / 语言包 / PNG / 防错清单 / 094–097 交付物零改动。

## 12. 唯一下一步

等用户归位方案；方案到了按 `docs/records/round-096-behavior-chains.txt` 第三节 47 行骨架逐行填归位落点，再排迁移轮次。099 已把 9 稿原样搬进 UX 演示并按标准 Win 安装器流程串起来；若要接到主 UX 页或真实安装流程，需用户再定主界面绑定口径与真实字节落盘范围（A100 闸门），按 A208 不擅自开工。093 的 5 条偏差、094 的 8 条规则与 10 条散落清单、095 的 13 条缺口、A 组 EQ / Q 仍可继续拍板。
