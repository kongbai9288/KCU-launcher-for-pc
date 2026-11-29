# 第 097 轮：安装器进度代码层（进度条 / 安装百分比 / 安装文件名）

| 项 | 值 |
| --- | --- |
| 编号 | 097 |
| 状态 | **代码已落地**：`src/core/installer_progress.rs` 832 行 / 18 单测，全量 lib `798 / 0`；设计稿 9 个 HTML 零改动、零复制入仓；`Cargo.toml` / `Cargo.lock` / `vendor/` 零 diff；`api::v1` 7 符号不变；功能池 `Planned 2` / `DataLayer 21` / `GateOnly 1` 不变（本能力不进 24 项 AX 池） |
| 依据 | `docs/spec/97-round-097-instructions.txt`（逐字 360 字节）；`00:34` / `00:133` / `00:137` / `00:164` / `00:175` / `00:207` / `00:230` / `00:245` / `00:248` / `00:9.1` / `00:9.2` / `00:14`；A15 / A18 / A35 / A73 / A100 / A116 / A140 / A145 / A150 / A158 / A159 / A164 / A177 / A180 / A181 / A201 / A202 / A203 / A204 / A206 / A208 / A210 / A211 / A216 / A230 / A241 / A243 / A244 / A246 / A248 / A249 / A250 / A252 / A254 / A258 / A259 / A264 / A265 / A266 / A268 / A270 / A271 |
| 前序 | 096 远端 `e6bb19b` / `1324 / 1324 ALL_MATCH True`、HEAD `f39803a`、DIRTY 0；096 唯一下一步「等用户归位方案」 |
| 本轮性质 | 用户 097 新任务：安装器设计稿补三样，**写代码不改 HTML**（`00:248` 覆盖 096 预告） |

## 2. 时间戳

开工 `Sun Nov 29 08:48:28 CST 2026`；代码落地与全量复跑 `Sun Nov 29 08:5x CST 2026` 前后，定稿数值见 `docs/verification/round-097.md`。

## 3. 本轮目标与范围

用户 097 逐字 360 字节：给出 `kongbai9288/kongbai` 仓库里一份 HTML 导出的安装器设计稿，指出「还没进度条与安袋百分比，安装文件名」，要求「你自己去加（不是改html而是写代码）」。按 `00:133` 原样落盘（含「安袋百分比」笔误，按 A182 逐字不改写，理解按「安装百分比」）。

按 A18 / `00:34` / `00:260` 逐行校验复读四份原文全文；按 A248 / A266 开轮核 27 份 spec 逐字副本，平台拼入的 `[user_doc]` / `[error_message]` / `[用户问题]` 标签不作用户当轮指令。按 A202 打开 `096-behavior-chains.md` 尾部核 096 唯一下一步；按 `00:248`，用户 097 的新明确任务覆盖该预告；按 A208 不代拍 EQ / Q、不执行 093–096 归位方案。

设计稿取回：raw 域名 404 后改走 GitHub API（tree → blob）只读下载 1135530 字节，解压出 9 个 HTML / 1655035 字节，逐页读注释与脚本头，9 页都显式写了「没有进度条」。**用户要求的「不是改html」按字面执行：9 个设计稿一个字节不改、一份不复制进仓库、不抽取其中任何 HTML / CSS / JS / 内嵌编码库代码**。补的是启动器代码：新增 Rust 模块把三样做成真实可计算、可持久化、可绑定的值。

## 4. 决定了什么（A203 逐值回显我的默认）

| 编号 | 决定 | 约束 |
| --- | --- | --- |
| D-097-1 | 097 定为安装器进度代码轮 | 用户「你自己去加」为明确授权；不执行归位方案、不代拍 EQ / Q、不动 2 项 `Planned` 优先级；连续未达通过按 `00:248` 覆盖，卡点逐条回显 |
| D-097-2 | 主交付物是代码 `src/core/installer_progress.rs`，不是 HTML | 设计稿 9 页零改动、零入仓；守卫核 `git ls-files` 无这 9 个文件、`src/` 无设计稿正文特征串 |
| D-097-3 | **进度条** = `bar_basis_points()` 0..=10000 按字节加权 + `bar_text(width)` 文本条 | 不用文件数加权、不写死宽度、宽度钳制 1..64；空队列返回 0 |
| D-097-4 | **安装百分比** = `percent()` 整数 0..100 + `percent_tenths()` 0..1000 一位小数 + `percent_text()` | 全部从 `bar_basis_points()` 派生，单一真值；不独立维护第二份百分比 |
| D-097-5 | **安装文件名** = `current_file()` 返回当前正在安装的文件名 | 名字全当不透明字符串；拒路径分隔符 / `..` / 盘符 / 控制字符；文件队列上限 64；不写死任何真实安装文件名 |
| D-097-6 | 9 页映射为 7 相显式 code + 3 个展示子码 | `guide / installing / install_ok / install_failed / uninstall_wait / uninstall_ok / uninstall_failed`；展示 `ai / plugin / bird` 只在 `installing` 切换；`TRANSITIONS` 8 对，表外转换一律拒收 |
| D-097-7 | 单一可绑定出口 `snapshot()` | 一次给三字段 + 已下 / 总量字节；统一信封 `change_event()` 只带派生数字，**文件名不进载荷** |
| D-097-8 | 持久化复用既有模块 | `robust::safe_join` / `read_or_default` / `Envelope` / `PROTECTED_FILES`；原子写 tmp + rename；12 类坏输入回默认；零新增第三方；`Cargo.*` / `vendor/` 零 diff |
| D-097-9 | 接线与交付 | `mod.rs` 加 `pub mod installer_progress;`，`boot.rs` 在 `dispatcher.launcher` 前插 `core.installer_progress`；新增守卫挂 CI；四件套 / 台账 / 两个 zip 一次提交（A11 / A205 / A254 / A216） |

未做的口子（按 A100 / A208 不擅自启动）：真实安装文件字节落盘、UI 宿主绑定、9 页动画与进度条的视觉叠放、安装源与端点、卸载真实执行。代码只提供值，不碰渲染层闸门。

## 5. 接口终点核对（`00:137`）— A244 要求显式核

| 引用点 | 097 形态 |
| --- | --- |
| `src/core/installer_progress.rs` | 新增 832 行 / 18 单测；导出 3 个枚举、`InstallFile` / `InstallerProgress` / `ProgressSnapshot`、三字段函数、状态机、持久化、事件 |
| `src/core/mod.rs` / `src/core/boot.rs` | 各加 1 行接线；`core.*` 稳定 ID 新增 `core.installer_progress`，位置在 `dispatcher.launcher` 前 |
| `src/core/ax.rs` / `src/api.rs` | 零改动；24 项 AX 状态与 conflict 原样；v1 7 符号 / 4 条 `pub use` 不变（A246）；本能力登记为「097 新增，不在 24 项 AX 池内」 |
| 设计稿 9 个 HTML | 零改动、零入仓；仅登记文件名 / 字节 / SHA-256 / 语义锚点 |
| `Cargo.toml` / `Cargo.lock` / `vendor/` / `docs/licenses/` / `THIRD-PARTY-NOTICES.md` | 零 diff |
| UX HTML / 两语言包 / 56 PNG / 防错清单 | 零 diff；A100 渲染层闸门未触发 |
| 097 新增 | 97 号 spec、readback / decision / verification / demo、守卫、CI step、台账补记 |

## 6. 代码怎么算的（用户点名三样）

```
total_bytes = Σ file.total                    // u128 求和，避免溢出
done_bytes  = Σ min(file.done, file.total)
bar         = min(done * 10000 / total, 10000)   // 按字节加权，非按文件数
percent     = bar / 100                       // 0..100
percent_tenths = bar / 10                    // 0..1000，一位小数
percent_text   = "{tens}.{ones}%"
bar_text(w)    = "[" + "#"*filled + "."*(w-filled) + "] " + percent_text
current_file   = 队列中第一个 active/pending 文件的 name；全部 done 后为 None
```

`advance(id, bytes)` 用 `saturating_add` 后 `min(total)`，写满自动置 `done` 并把下一个 `pending` 置 `active`，因此 `current_file()` 会随安装推进自动切换。`finish()` 只在队列非空且全部 `done` 时允许进入 `install_ok`。12 类坏输入（非 JSON / 根非对象 / 未知键 / schema≠1 / 未知相 / 未知展示 / files 非数组 / 超限 / 条目非对象 / id 重复或非法 / 名称非法 / total=0 / done>total / 未知 state / 文件过大 / 路径被拒）统一 DEGRADE 回默认。

示例（两个文件 100 + 300 字节）：a 写满 → 条 2500 / 25.0% / 当前名切到 b；b 再写 100 → 条 5000 / 50.0% / `[#####.....] 50.0%`；全写满 → 100.0% / 当前名 None。单测逐值锁死这些结果。

## 7. 交付快照

本轮一次提交把代码 / 接线 / 守卫 / CI / 四件套 / 台账补记纳入主快照；推送后只读核远端 ref 与完整 tree，逐项 ALL_MATCH 结果写入 `docs/records/rounds.md` 097 补记（A206，不用模板值）。开工 A145 补验为 `e6bb19b` / `1324 / 1324 / ALL_MATCH True`。两个 zip 按 A205 重打。全仓零凭据；`scripts/__pycache__/` 保持 0 项；临时生成脚本用后即删。

## 8. 验证

| 项 | 值 |
| --- | --- |
| `cargo test --offline --lib`（097 实跑 ×3） | **798 / 0**（新增 18 单测；780 → 798） |
| 集成段 1（097 实跑） | 26 / 0（6 + 7 + 7 + 6，RC=0） |
| `cargo test --offline --doc`（097 实跑） | 0 / 0（RC=0） |
| 全量（分段求和，A252） | **837 / 0**（lib 798 + 集成段 1 26 + 真加载两段 13 + doc 0；097 六段与 Win GNU 全部本轮实跑） |
| Windows GNU 交叉检查（097 实跑） | RC=0 / 30.61 s / 零 warning |
| 守卫 | 40 个（39 个 `*_guard.py` 含本轮新增 1 个 + `p09_scan.py`），补齐 097 四件套后 0 FAIL |
| 双向注入 | 实跑输出见 `docs/verification/round-097.md` 第 3 节，按实记数（A159 不凑数） |
| CI 三 job | 按 A116 实跑真实命令 |
| 独立验证 | 部分通过，未发通过标记 |

## 9. 自我批判

| 编号 | 真问题 | 处置 |
| --- | --- | --- |
| E390 | 097 首跑 lib `797 passed; 1 failed`：`progress_is_byte_weighted_not_file_count_weighted` 夹具把 10/1000 字节写成 `bar=100, percent=0`，实际按字节加权应 `percent=1`。按字节加权的实现是对的，错的是夹具预期 | 按 `00:9.2` / A180 / A264 保留首跑回显，实现零改动，夹具改 `percent=1` 并补 `percent_tenths=10` 与「按文件数会误报 50%」的反例断言，断言强度不降；复跑 3 次 `798 / 0` |
| E391 | 首版 `bar_text(1000)` 测试拿 `String` 与 `&String` 比较，编译期 `E0277`；同版 `set_showcase` 断言写成双重否定费解式 | 两处均为测试写法错，实现零改动；改 `format!` 直接比较与直白 `assert!(...)`，编译通过 |
| E392 | raw 域名直取设计稿返回 14 字节 `404: Not Found`；首版 blob 请求用截断的 12 位 SHA 触发 422 | 改走 GitHub API tree 取完整 40 位 SHA 再取 blob，取回 1135530 字节；路径记入 readback，不臆测失败也不重复推送（A145） |
| E362 | `scripts/ax_guard.py` 显式断言表删去 `'AX08'` 后仍 `AX_GUARD_OK`（088 登记的历史守卫缺口） | 097 不扩大 diff 修历史守卫；保持未证实 |
| E284 | `00:175` 复用同一模块与连续多轮新建模块的张力 | 097 复用 `robust` / `Envelope` / `PROTECTED_FILES`，新增 1 个实现模块；整体未完全消除，仍登记 |
| E393 | 首轮 16 组注入出现 1 组假 OK：`design_page_sha_deleted` 把 `\| \`引导安装页.html\` \|` 改成 `\| \`X引导安装页.html\` \|`，守卫用 `p not in rb` 子串判断仍算登记；额外自检 `design_html_into_repo` 也假 OK —— `git ls-files` 默认 `core.quotepath=true` 把中文名转义成八进制，路径子串匹配不到 | 改行首精确正则 `^\| \`页面名\` \|…\| \`16位SHA\` \|` 并改用 `git -c core.quotepath=false ls-files`；修后 16 组全真 FAIL、0 假 OK，额外 6 组自检也全真 FAIL（A241 / A270） |
| E394 | `scripts/feature_locations_guard.py` 写死「093 位置清单必须含所有 `src/core/*.rs`」，097 新增 `installer_progress.rs` 后误报 `module_missing` | 按 E366 动态化先例：093 清单是当时快照，之后新增模块不塞进历史快照，但必须在任一 `round-*-full-readback.md` / `docs/decisions/*.md` 里逐字登记，否则仍 FAIL；守卫强度不降、093 历史文件零改动 |

预防项（未发生，不计已失败）：A140 / A254 提交前核锁与运行中 git 进程；A268 G2 四份原文与 G3 `## 2` / `## 9` / `## 10` 锚点一次排对；A265 演示五数组对齐；A252 分段口径；A206 远端未推成不写模板值；A258 凭据字面量分部件拼接；A259 编号与行号分开核；A271 新测试标识符核全仓禁用表（本轮函数名避开 `catalog()` / `Popup::new(` / `PopupKind::`）；A205 zip 按 tracked 清单打包。A241 / A270：新守卫逐值核三个函数签名、计算式、事件体、9 页 SHA 与入仓状态，不靠全文子串。A243：守卫 FAIL 但行为测试仍通过的约束（三字段真实性、设计稿零改动、事件不泄名）如实登记「由守卫持有」，不改测试凑失败、不降守卫断言。

自评 7（7 → 7 → 7）。扣分：2 项仍 `Planned`；EQ-01 ~ EQ-13 与 4 项 Q-C 未拍；31 条历史 Q 未拍；093–096 的归位方案与 47 行骨架未拍且未执行；真实安装字节落盘 / UI 宿主绑定 / 9 页动画叠放未启动；E362 历史守卫缺口未修；6 项低可信度转述未交叉印证；`00:9.1` 卡点与拍板闭环未闭环。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 97 号 spec 逐字 360 字节（含笔误）、四份原文逐行校验复读（261 / 520 / 268 / 64 行）、设计稿经 GitHub API 只读取回 9 页 / 1655035 字节并逐页 SHA 登记、9 页 HTML 零改动零入仓、三字段真实函数与 18 单测、lib `798 / 0` ×3、集成段 1 `26 / 0`、doc `0 / 0`、分段 `837 / 0`、40 守卫 0 FAIL、双向注入实跑、CI 三 job 通过、零新增第三方、`Cargo.*` / `vendor/` 零 diff、v1 7 符号不变、24 项 AX 状态不变、A145 远端补验（`e6bb19b` / 1324 ALL_MATCH True）、A202 / `00:248` 覆盖核、A211 / A164 分列、A244 合规复核、`00:230` 联网核实、A248 / A266 预检、A249 097 四件套、A268 G2/G3、`00:137` / `00:245` 显式核、097 占位符 0、097 提交与推送结果见补记 |
| 已失败 | E213 / E214 / E233 / E244 / E252 / E275 / E285 / E302 / E314 / E321 / E322 / E330 / E331 / E340 / E341 / E342 / E346 / E349 / E350 / E351 / E352 / E353 / E356 / E357 / E360 / E361 / E363 / E366 / E367 / E369 / E370 / E371 / E374 / E375 / E377 / E378 / E379 / E380 / E382 / E383 / E384 / E385 / E386 / E387 / E388 / E389 / E390 / E391 / E392 / E393 / E394；035–047 历史格式缺失（不补写） |
| 未证实 | E362、EQ-01 ~ EQ-13（13 条）、Q-C01 / Q-C02 / Q-C08 / Q-037-01、Q-091-01 / 02 / 03、Q-067-01 ~ Q-067-03、Q-070-01、Q-071-01 / Q-071-02、Q-072-01 / Q-072-02、Q-073-01 / Q-073-02、Q-074-01 / Q-074-02、Q-075-01 / Q-075-02、Q-076-01 / Q-076-02、Q-077-01 / Q-077-02、Q-078-01 / Q-078-02、Q-079-01 / Q-079-02、Q-080-01 / Q-080-02、Q-081-01 / Q-081-02、Q-082-01 / 02 / 03、Q-090-01 / Q-090-02、2 项 `Planned`、093 的 5 条偏差、094 的 8 条规则与 10 条散落归位、095 的 13 条缺口、096 的 47 行骨架归位字段、9 页动画与进度条的视觉叠放口径、6 项低可信度转述、逐版本归属、B05 源仓库与许可、`11:242` 时长路径 |
| 未启动 | 真实网络 IO、DoH、浏览器授权、UI 宿主与渲染、子进程隔离、32 位 / MSVC / Win7 运行时、文件位置迁移执行、真实安装文件字节落盘、安装源与端点、卸载真实执行、9 页动画与进度条视觉叠放、真实图片像素调整与缩放、Studio 六动作、真实 `.litematic` / `.schem` 解析、真实 NBT 读取写回、vianbt 库引入、插件加载执行、二维码生成、地形探索、全屏地图、纹理导出、3D 旋转预览、皮肤下载、真实下载任务字节落盘、音乐播放、MC 百科站点接入、开服文档撰写、备份压缩包落盘 |
| 受阻 | 无（远端 Git Data API 通道正常；raw 域名 404 已改 API 取回，不计受阻；2 项 `Planned` 属未启动） |

按 `00:245`，存在已失败 / 未证实 / 未启动，**不发通过标记**（`00:9.1`）。

## 11. 本轮文档更新

97 号 spec、`round-097-full-readback.md` / `097-installer-progress.md` / `round-097.md` / `demos/round-097-installer-progress.html`；`src/core/installer_progress.rs` / `src/core/mod.rs` / `src/core/boot.rs`；`rounds.md` / `ax-feature-pool.md` / `code-ownership-audit.md` / `requirement-compliance-audit.md` / `interface-log.md` / `pending-question-environments.md` / `docs/index.md` 补记；`scripts/installer_progress_guard.py` 与 `.github/workflows/ci.yml` 新 step。设计稿 9 个 HTML、`Cargo.toml` / `Cargo.lock` / `vendor/` / UX / 语言包 / PNG / 防错清单 / 094 / 095 / 096 交付物零改动。

## 12. 唯一下一步

等用户归位方案；方案到了按 `docs/records/round-096-behavior-chains.txt` 第三节 47 行骨架逐行填归位落点，再排迁移轮次。097 代码已提供进度条 / 百分比 / 安装文件名的可绑定出口 `snapshot()`；若要把这三样接到 9 页动画上，需用户先定视觉叠放口径与 UI 宿主（A100 闸门），按 A208 不擅自开工。093 的 5 条偏差、094 的 8 条规则与 10 条散落清单、095 的 13 条缺口、A 组 EQ / Q 仍可继续拍板。
