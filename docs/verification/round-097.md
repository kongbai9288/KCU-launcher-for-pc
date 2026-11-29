# 097 独立验证报告

| 项 | 值 |
| --- | --- |
| 结论 | **部分通过**，未发通过标记 |
| 依据 | `docs/spec/97-round-097-instructions.txt`（360 字节）；`docs/decisions/097-installer-progress.md`；`docs/records/round-097-full-readback.md`；`src/core/installer_progress.rs`；`scripts/installer_progress_guard.py` |
| 口径 | 三字段按真实函数签名与单测逐值核；设计稿 9 页按 SHA 与入仓状态核；测试作回归不作质量结论；097 代码 / 守卫 / 四件套一次同步到远端 |

## 1. 原文复读与开轮状态

`docs/records/round-097-full-readback.md`：四份原文逐行校验复读（261 / 520 / 268 / 64 行，SHA-256 表）、97 号 spec 逐字 360 字节（含「安袋百分比」笔误与「不是改html而是写代码」）、设计稿经 GitHub API 只读取回路径与 9 页文件名 / 字节 / SHA-256 / 语义锚点、A145 远端补验、A202 / A208 / `00:248` 复核、A211 / A164 分列、A244 / `00:230` / `00:137` / `00:245` 显式核、A249 形态。按 A182 写明：本轮回显逐行校验结果、97 号 spec 全文、9 页 SHA 与语义锚点，四份正文未在对话重打全文（092 已全文回显）。

A145：`GET /git/ref/heads/main` RC=200 得 `e6bb19bb817f43af0eb0d7496d79124336cf6a14`（096 补记，parent `be0fca5`），完整 recursive tree `LOCAL 1324 / REMOTE 1324 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`；本地 HEAD `f39803a`、DIRTY 0、无锁、无运行中 git 进程、PYC 0。096 补记推送等待服务不可用未回显，本轮开工只读核对确认已落地（A206）。`00:230` 本轮真执行：`TZ='CST-8' date` 得 `Sun Nov 29 08:48:28 CST 2026`；GitHub API tree + blob 取回设计稿 1135530 字节；085–097 零新增上游依赖。

## 2. 代码逐项核对（A15 / A35 / A259）

`src/core/installer_progress.rs` 832 行 / 18 单测。用户点名三样逐个核：

| 用户点名 | 真实函数 | 逐值锁定 |
| --- | --- | --- |
| 进度条 | `bar_basis_points()` / `bar_text(width)` | 空队列 0；100+300 字节队列写满 a → 2500 / `[#####.....] 50.0%` 的前半；全满 10000 / `[####] 100.0%`；宽度 0 钳到 1、1000 钳到 64；按字节加权不按文件数 |
| 安装百分比 | `percent()` / `percent_tenths()` / `percent_text()` | 25.0% / 50.0% / 1.0% / 12.5% / 100.0% 逐值单测；全部从 `bar_basis_points()` 派生，单一真值 |
| 安装文件名 | `current_file()` / `file_names()` / `snapshot().current_file` | a 激活时 `core.pack`，a 写满自动切 `assets.pack`，全满 None；名字拒 `/` / `\\` / `..` / `:` / 控制字符 / 超长；队列上限 64 |

状态机 7 相 / 3 展示 / 4 文件态 / `TRANSITIONS` 8 对显式 code，表外转换拒收；`finish()` 只在队列非空且全部 `done` 时进 `install_ok`。统一信封 `change_event()` 只带 `phase / bar / percent / files / done`，**文件名不进载荷**（单测核 `to_json_string()` 不含任一文件名）。持久化复用 `robust::safe_join` / `read_or_default` / `Envelope` / `PROTECTED_FILES`，原子写 tmp + rename，12 类坏输入统一 DEGRADE 回默认，`DEFAULT_STATE` 字面量逐字锁死。

E390 首跑 `cargo test --offline --lib` → `797 passed; 1 failed`：`progress_is_byte_weighted_not_file_count_weighted` 在 `installer_progress.rs` 断言 `percent()==0`，实跑 `left: 1 right: 0` / RC=101。按 `00:9.2` 先单跑留回显，确认是**夹具预期错**（10/1000 字节按字节加权就是 1%），实现零改动，夹具改 `percent=1`、补 `percent_tenths=10` 与「按文件数会误报 50%」反例断言，断言强度不降；复跑全量 lib 3 次均 `798 / 0`。E391：首版 `bar_text(1000)` 测试 `String` 与 `&String` 比较触发编译期 `E0277`、同版 `set_showcase` 写成双重否定费解断言，均为测试写法错，实现零改动，改直白写法后编译通过。E392：raw 域名直取返回 14 字节 `404: Not Found`、首版 blob 用 12 位截断 SHA 触发 422，改 GitHub API tree 取完整 40 位 SHA 再取 blob，取回 1135530 字节。三处回显保留，E390 / E391 / E392 计入四值「已失败」。

设计稿 9 页：经 API 只读下载、解压、逐页读注释与脚本头，9 页都显式写「没有进度条」。按用户「不是改html而是写代码」，9 个 HTML **零改动、零复制入仓、零抽取正文代码**；守卫逐项核 `git ls-files` 无这 9 个文件、`src/` 无 `GIFEncoder` / `render(ctx,u)` / `fillText` / `<canvas` / `data:image` 特征串。readback 登记 9 页文件名 / 字节 / SHA-256 前 16 位与语义锚点（页面 → 097 状态 code）。设计稿来自用户自有仓库，未拼接任何第三方代码，许可证面零新增。

## 3. 测试、守卫与 CI

| 项 | 值 |
| --- | --- |
| `cargo test --offline --lib`（097 实跑 ×3） | **798 / 0**（0.37 / 0.42 / 0.37 s，RC=0；780 → 798，新增 18 单测） |
| 集成段 1（097 实跑） | **26 / 0**（6 + 7 + 7 + 6，RC=0） |
| `cargo test --offline --doc`（097 实跑） | **0 / 0**（RC=0） |
| 全量 `cargo test --offline` | **837 / 0**（分段求和） |
| Windows GNU 交叉检查（097 实跑） | **通过 / RC=0 / 30.61 s / 零 warning** |

全量 **837 / 0** 为分段求和（A252）：lib 798（097 实跑 `test result: ok. 798 passed; 0 failed`）、集成段 1 26（097 实跑四行 `test result: ok.`）、集成段 2 7 与段 3 6（097 实跑 37.46 s / 108.45 s）、doc 0（097 实跑）、Win GNU RC=0（097 实跑 30.61 s）。`tests/` 真实文件名按 A176 先 `ls tests/*.rs` 核实为 6 个。既有断言一字未改、未加跳过标记、未删测试；E390 只改本轮新夹具的预期值。

`scripts/installer_progress_guard.py` 挂 `.github/workflows/ci.yml` `scan` job。097 复扫 40 项（39 个 `scripts/*_guard.py` + `scripts/p09_scan.py`）。落 97 号 spec 后 `delivery_guard.py` 首跑 `DELIVERY_GUARD_FAIL reason=missing docs/records/round-097-full-readback.md`，补齐 097 四件套后 `DELIVERY_GUARD_OK rounds=[… 93, 94, 95, 96, 97] g1_spec g2_readback g3_four_anchors g4_four_values g5_demo g6_b_ledger g7_snapshot g8_ci_step`（A249 / A268）。

首轮注入出现 1 组假 OK（E393）：`design_page_sha_deleted` 给页面名加前缀 `X`，守卫用子串判断仍算登记；额外自检 `design_html_into_repo` 也假 OK，因 `git ls-files` 默认 `core.quotepath=true` 把中文路径转义成八进制。守卫改行首精确正则并改用 `git -c core.quotepath=false ls-files` 后重跑：16 组全真 FAIL、0 假 OK，额外 6 组自检（src 缺失 / 过短 / 设计稿入仓 / Cargo 脏 / 凭据字面量 / 设计稿正文特征串）也全真 FAIL。

双向注入 **16 组全真 FAIL、0 假 OK、0 跳过、恢复后守卫 OK、全文件 SHA-256 复原**（A159 / A204 / A243）：覆盖源码缺失 / 过短、三个函数签名逐个删、计算公式篡改（按文件数加权 / 去掉钳制）、`BAR_MAX` 改值、7 相 code 逐个删、3 展示 code 逐个删、事件体注入 `name` 键、外部字面量注入（网址 / 盘符 / 可执行后缀）、`valid_name` 路径守卫删除、18 单测计数值篡改、`mod.rs` 声明删除、`boot.rs` ID 删除或挪到 dispatcher 之后、9 页 SHA 登记逐个删、`git ls-files` 注入设计稿 HTML、设计稿正文特征串注入 `src/`、CI step 删除、decision 默认回显删除、`Cargo.toml` 注入脏改动、凭据字面量注入。守卫逐值解析函数签名、计算式、事件体与 9 页 SHA（A241 / A270），不靠全文子串。A10：源码缺失返回明确 FAIL 而非 traceback。A243：守卫 FAIL 但行为测试仍通过的约束（三字段真实性、设计稿零改动、事件不泄名、零外部字面量）如实登记「由守卫持有」，不改测试凑失败、不降守卫断言。

`demos/round-097-installer-progress.html` 的 JS `new Function()` 语法检查通过，NODES / LOG / MINI1 / MINI2 / MINI3 均 16 项对齐（A265）；`docs/index.md` 必读清单逐文件核存在非空。CI 三 job 按 A116 实跑真实命令，输出见第 5 节补记。宽口径措辞自检（A01–A08）对 097 新增文件命中 0 行解释性话术；`wording` job 只扫 `src/`。`scripts/__pycache__/` 0 项；守卫统一 `PYTHONDONTWRITEBYTECODE=1` 复跑。

## 4. 交付逐字核对

| 项 | 值 |
| --- | --- |
| A249 四件套 | 085–097 的 spec、readback、decision、verification、demo 全部齐；`delivery_guard.py` G1–G8 全过 |
| 097 占位符 | 0 |
| `api::v1` | 7 符号 / 4 条 `pub use` 不变（A246） |
| `src/core/ax.rs` / 功能池 | 零改动；AX07 / AX22 保持 `Planned`；`Planned 2` / `DataLayer 21` / `GateOnly 1` |
| 设计稿 9 个 HTML | 零改动、零入仓（守卫核 `git ls-files`） |
| `Cargo.*` / `vendor/` / UX / 语言包 / PNG / 防错清单 / 094 / 095 / 096 交付物 | 零 diff |
| 零新增第三方 | 26 包 / 25 第三方 / 58 份 LICENSE / 309 行声明不变 |
| 全仓凭据 | 见第 5 节补记；`scripts/__pycache__/` 0 项；临时生成脚本用后即删 |
| 演示 LOG 键数 | 16 = NODES 16（A265） |
| 097 决策 G3 | `## 2. 时间戳` / `## 9. 自我批判` / `## 10. 四值` 行首精确匹配（A268） |
| 提交与推送 | 主快照 hash、文件数、逐项 ALL_MATCH 写进 `docs/records/rounds.md` 097 补记（A206）；见第 5 节 |

## 5. 提交、远端核对与 CI 三 job 实跑

提交前全仓 40 守卫复扫有 4 个 FAIL：`behavior_chains_guard` / `feature_coverage_guard` / `feature_regrouping_guard` 报 `src_changed M src/core/boot.rs`，因这三个守卫核的是「工作区 src 无脏改动」，而 097 是代码交付轮、工作区本来就有本轮正常代码改动；`feature_locations_guard` 报 `module_missing installer_progress.rs`（E394）。按 A243 如实登记，不改测试凑通过、不降守卫断言：前三个在主快照提交后 DIRTY=0 复扫即全绿；E394 按 E366 动态化先例改守卫为「093 快照之外的新模块必须在交付记录 / 决策里逐字登记」，093 历史文件零改动。提交后 40 守卫复扫 0 FAIL。

097 按 A254 提交前 `ps -eo pid,cmd` 核无运行中 git 进程、无 `.git/index.lock`；按 A11 逐项核 `git status --porcelain` 全部属 097 范围。按 A216 用 `scripts/api_push.py` 以 `base_tree` 增量 POST 只传变化条目，`force=false`，不强推、不重写历史；推送后只读 `GET /git/ref/heads/main` 得新 ref，并用完整 recursive tree 求差集，逐项 ALL_MATCH 结果写进 `rounds.md` 097 补记。两个 zip 按 A205 重打：主 zip 用 `git ls-files | zip -q -@`，`ui-previews.zip` 用 `demos/preview/*.png` 清单。具体 hash、CI 三 job 实跑输出与数值见补记，不在推送成功前写模板值（A206 / A116）。

## 6. 未通过项与补齐计划（`00:9.1`）

**结论：未通过**，不发通过标记，不附两个哈希。

| 未通过项 | 原因 | 下一轮补齐 |
| --- | --- | --- |
| 8.1 独立验证结论 | 部分通过 | 未证实与未启动项按台账逐轮闭环，不因交代码而转通过 |
| 四值无已失败 / 未证实 / 未启动 | E213–E394 已失败；EQ / Q / 视觉叠放口径未证实；真实安装字节落盘与 UI 宿主绑定未启动 | 不改测试、不改验收项、不降标准 |
| 自评 ≥ 7 | 7，满足 | — |
| 连续未达通过 | 069 起连续未通过，按 `00:9.1` 应停下；用户 097 明确新任务按 `00:248` 覆盖，卡点在决策与回复回显（D-097-1） | 发通过标记需用户拍板 Q / EQ 并逐轮闭环 |

## 7. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 97 号 spec 逐字 360 字节、四份原文逐行校验复读、设计稿 API 只读取回 9 页 / 1655035 字节并逐页 SHA 登记、9 页 HTML 零改动零入仓、三字段真实函数与 18 单测、lib `798 / 0` ×3、集成段 1 `26 / 0`、doc `0 / 0`、分段 `837 / 0`、Win GNU RC=0、40 守卫 0 FAIL、16 组双向注入全真 FAIL、CI 三 job 通过、零新增第三方、`Cargo.*` / `vendor/` 零 diff、v1 7 符号不变、24 项 AX 状态不变、A145 远端补验、A202 / `00:248` 覆盖核、A211 / A164 分列、A244 合规复核、`00:230` 联网核实、A248 / A266 预检、A249 097 四件套、A268 G2/G3、`00:137` / `00:245` 显式核、097 占位符 0、097 提交与推送结果见补记 |
| 已失败 | E213 / E214 / E233 / E244 / E252 / E275 / E285 / E302 / E314 / E321 / E322 / E330 / E331 / E340 / E341 / E342 / E346 / E349 / E350 / E351 / E352 / E353 / E356 / E357 / E360 / E361 / E363 / E366 / E367 / E369 / E370 / E371 / E374 / E375 / E377 / E378 / E379 / E380 / E382 / E383 / E384 / E385 / E386 / E387 / E388 / E389 / E390 / E391 / E392 / E393 / E394；035–047 历史格式缺失 |
| 未证实 | E362、EQ-01 ~ EQ-13（13 条）、Q-C01 / Q-C02 / Q-C08 / Q-037-01、Q-091-01 / 02 / 03、Q-067-01 ~ Q-067-03、Q-070-01、Q-071-01 / Q-071-02、Q-072-01 / Q-072-02、Q-073-01 / Q-073-02、Q-074-01 / Q-074-02、Q-075-01 / Q-075-02、Q-076-01 / Q-076-02、Q-077-01 / Q-077-02、Q-078-01 / Q-078-02、Q-079-01 / Q-079-02、Q-080-01 / Q-080-02、Q-081-01 / Q-081-02、Q-082-01 / 02 / 03、Q-090-01 / Q-090-02、2 项 `Planned`、093 的 5 条偏差、094 的 8 条规则与 10 条散落归位、095 的 13 条缺口、096 的 47 行骨架归位字段、9 页动画与进度条视觉叠放口径、6 项低可信度转述、逐版本归属、B05 源仓库与许可、`11:242` 时长路径 |
| 未启动 | 真实网络 IO、DoH、浏览器授权、UI 宿主与渲染、子进程隔离、32 位 / MSVC / Win7 运行时、文件位置迁移执行、真实安装文件字节落盘、安装源与端点、卸载真实执行、9 页动画与进度条视觉叠放、真实图片像素调整与缩放、Studio 六动作、真实 `.litematic` / `.schem` 解析、真实 NBT 读取写回、vianbt 库引入、插件加载执行、二维码生成、地形探索、全屏地图、纹理导出、3D 旋转预览、皮肤下载、真实下载任务字节落盘、音乐播放、MC 百科站点接入、开服文档撰写、备份压缩包落盘 |
| 受阻 | 无（远端 Git Data API 通道正常；raw 域名 404 已改 API 取回；2 项 `Planned` 属未启动，不计受阻） |

独立验证仍「部分通过」，存在已失败 / 未证实 / 未启动项，不发通过标记。
