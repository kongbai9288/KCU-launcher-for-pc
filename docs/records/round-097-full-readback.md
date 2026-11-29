# 097 开工逐字复读记录

开工 `Sun Nov 29 08:48:28 CST 2026`。按 A18 / `00:34` / `00:260`，开工用逐行校验命令复读四份原文全文：`docs/spec/00-requirements.txt` 261 行 / 16422 字节、`docs/checklists/ai-errors.md` 520 行 / 55513 字节（末条仍为 A271）、`docs/spec/11-features-input.txt` 268 行 / 17096 字节、`docs/spec/12-server-features-input.txt` 64 行 / 4970 字节，四份逐行过一遍并核字节 / 行数 / SHA-256。按 A182 写明回显范围：本轮回显的是四份原文的逐行校验结果、97 号 spec 逐字全文、设计稿 9 页文件名 / 字节 / SHA-256 / 语义锚点；四份正文未在对话里重打全文（092 轮已全文回显）。复读在写任何代码 / 文档之前完成。

| 文件 | 字节 | 行 | SHA-256 |
| --- | --- | --- | --- |
| `docs/spec/00-requirements.txt` | 16422 | 261 | `23ffbf3fe341ce4f7757e8c9ca8a6de81da3b312124aaab0802930c4d798f295` |
| `docs/checklists/ai-errors.md` | 55513 | 520 | `692095a054dbc08592d1f2d28a6c118ee9eda741106786cd81f27370882bdfcd` |
| `docs/spec/11-features-input.txt` | 17096 | 268 | `1c3ff1a282863dfb6a3255a2efbbe4c8cfe6f0247d0828bbb8b15dad3b15a33c` |
| `docs/spec/12-server-features-input.txt` | 4970 | 64 | `03a62d90a2325fdf5c71157b2026a359343e753676527d36b83cb845e14c3d88` |
| `docs/spec/97-round-097-instructions.txt` | 360 | 0 | `3e5e5ee78b60c2649008c4da60ab5346652629a99973093e9eaffcd7f98b1bc5` |
| `docs/spec/96-round-096-instructions.txt` | 3 | 0 | `9ee0280bc49cff49f255f6e06d538c0aa025e06eb2d10a8d5138bcb3b038b655` |
| `docs/decisions/096-behavior-chains.md` | 16335 | 105 | `57c6af8d4db0a23bcf6935fce32e6d93c2fd0bb08d4ecec66695a4225549759d` |
| `docs/records/round-096-behavior-chains.txt` | 82138 | 590 | `bef1008a6386344e48294b1db751bfddc2b8d39ed6073ad7e46887ff0ba4c0b0` |
| `src/core/installer_progress.rs` | 28805 | 834 | `68ce569ab8638725b346ef4f5b7990f962d4abcfd5cd41ff4be30111e5e119d0` |
| `src/core/mod.rs` | 935 | 49 | `1011ddf93042635554a9464f20f20c941ef6f3c5aa53436516af4940b6f05b02` |
| `src/core/boot.rs` | 18227 | 565 | `54f4addb7456beec4b7f4590999f6a218a2d1e8d2c5602b6b44ceaa753374a65` |

## 97 号 spec 逐字

360 字节，SHA-256 `3e5e5ee78b60c264`。原文含「安袋百分比」这一笔误，按 `00:133` 原样落盘、不改写；理解按「安装百分比」处理，笔误不进代码标识符。原文含「不是改html而是写代码」，本轮据此**不改设计稿 9 个 HTML**，新增 Rust 代码模块。

```
https://github.com/kongbai9288/kongbai/blob/main/%E6%96%87%E4%BB%B6%EF%BC%88html%E5%AF%BC%E5%87%BA-%E6%B2%A1%E6%9C%89%E6%B7%BB%E5%8A%A0%E8%BF%9B%E5%BA%A6%E6%9D%A1-%E6%B2%A1%E6%9C%89%E7%BB%86%E5%8C%96%E9%85%8D%E7%BD%AE%EF%BC%89.zip中有安装器设计稿，还没进度条与安袋百分比，安装文件名。你自己去加（不是改html而是写代码）
```

## 设计稿取回路径（只读）

`raw.githubusercontent.com` 走代理返回 `404: Not Found`（14 字节）；改走 `api.github.com`：`GET /repos/kongbai9288/kongbai` 得默认分支 `main`、`GET /git/trees/main?recursive=1` 得 50 项、目标 blob 完整 SHA `df7e216236ee77607b7c521c378e7a65b2f36151` / 1135530 字节、`GET /git/blobs/{sha}` 取 base64 解码落盘 `PK\x03\x04`。解压得 9 个 HTML / 1655035 字节。设计稿只作只读输入：文件名 / 字节 / SHA-256 / 语义锚点登记入本表，**不复制任何 HTML、CSS、JS 或内嵌第三方编码库进仓库**，不改一个字节。守卫逐项核 `git ls-files` 里没有这 9 个文件、`src/` 里没有设计稿正文特征串。

| 设计稿页面 | 字节 | SHA-256 前 16 | 097 状态 code | 原文状态 |
| --- | --- | --- | --- | --- |
| `引导安装页.html` | 950566 | `4d0adebf71fa555a` | `guide` | 静态页，中央「安装>」按钮；无播放条、无进度条 |
| `安装时展示-ai高度赋能展示页.html` | 35697 | `f5bab94773c7d41c` | `installing / ai` | 终端 × 自动化 AI 动画，80 帧级；无进度条 |
| `安装时展示-插件高自定义展示页.html` | 34742 | `85b4e8a5bf8c8f32` | `installing / plugin` | 插件切换结构重排动画；无进度条 |
| `安装时展示-文件飞鸟传书动画.html` | 38925 | `8ea6fe878fcdc33f` | `installing / bird` | 跨端互传线条动画；无进度条 |
| `安装成功页.html` | 31996 | `c6407cb4497906bb` | `install_ok` | 显式写「没有：…进度条…」 |
| `安装失败页.html` | 30600 | `e7b430575c22c519` | `install_failed` | 显式写「没有…进度条、错误码、日志、重试按钮」 |
| `卸载等待页.html` | 471459 | `98d4d32e3cf04563` | `uninstall_wait` | 生图版等待插画；显式写「进度条 / 按钮 / 卸载控件」都无 |
| `卸载成功页.html` | 30450 | `7a44c6f560b3ecb4` | `uninstall_ok` | 显式写「没有…进度条…」 |
| `卸载失败页.html` | 30600 | `4e87dbb4598b791b` | `uninstall_failed` | 显式写「没有…进度条…」 |

9 页全部是 canvas 动画 / 静态页，注释里逐页显式写了「没有进度条」。用户点名缺的三样：**进度条**、**安装百分比**、**安装文件名**。097 不往这 9 个 HTML 里补 DOM，改在 `src/core/installer_progress.rs` 里把三样做成真实可计算、可持久化、可绑定的代码值。

## A248 / A266 预检

按 A248 开轮核 97 / 96 / 95 / 94 / 93 / 92 / 91 / 90 / 89 / 88 / 87 / 86 / 85 / 84 / 83 / 82 / 81 / 80 / 79 / 78 / 77 / 76 / 75 / 74 / 73 / 72 / 71 号 spec 逐字副本：97 号 360 字节完整句、96 号 3 字节 `干`、95 号 42 字节完整句、94 号 357 字节完整句、93 号 183 字节完整句、82 号 159 字节完整句、72 号 117 字节澄清句，其余均仅 3 字节 `干`。按 A266，平台拼入用户位次的 `[user_doc 1 begin]` / `[error_message] 资源解析服务请求失败` / `[用户问题]` 标签不作用户当轮指令、不据此写偏离、不进 `00:133` 逐字副本；071 归因已于 072 撤回。工具从未禁用。副本里没有的文字不写成用户指令。

## A145 远端补验

只读 `GET /git/ref/heads/main` 得 `e6bb19bb817f43af0eb0d7496d79124336cf6a14`（096 补记，parent `be0fca5`），完整 recursive tree `LOCAL 1324 / REMOTE 1324 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`。本地 HEAD `f39803a`（096 补记）、TRACKED 1324、DIRTY 0、无 `.git/index.lock`、无运行中 git 进程、PYC 0。096 补记推送曾因等待服务不可用未回显，本轮开工只读核对确认已落地（A206），历史补记不重写。

## A202 / A208 / `00:248` 复核

按 A202 打开 `docs/decisions/096-behavior-chains.md` 尾部：096 唯一下一步为「等用户归位方案；方案到了按 47 行骨架逐行填」。按 `00:248`，用户 097 当轮给出的是**新的明确任务**（安装器设计稿补三样、写代码），覆盖该预告；按 A208 不代拍 EQ / Q、不擅自执行 093 / 094 / 095 / 096 的归位方案，也不把 097 硬塞进 24 项 AX 功能池。A 组 EQ / Q 仍全部「未证实（待拍板）」，2 项 `Planned` 状态与 conflict 不动。

用户 097 的「你自己去加」是明确授权，按 A203 逐值回显本轮默认：三字段口径、7 相状态机、3 个展示子码、按字节加权、文件名不进事件载荷、设计稿零改动（见 `docs/decisions/097-installer-progress.md` 第 4 节 D-097-1 ~ D-097-9）。

## A211 / A164 真读全文与对照

本轮真读四份原文，并逐行读设计稿 9 页（含注释与脚本头），逐页抽出「没有进度条」的原文声明。原文直接给出的：9 个页面名与状态语义、用户点名缺的三样、用户要求「写代码而不是改 html」。未决断：13 条 EQ / 4 项 Q-C / 31 条历史 Q / 2 项 `Planned` 网络前置 / 093 / 094 / 095 / 096 的归位方案 / 安装器真实文件字节落盘 / UI 宿主绑定 / 9 页动画与进度条的视觉叠放方式。实现状态按 9.3 分层，不与「原文直接给出」合并表述。

## A244 / `00:230` / `00:137` / `00:245` 显式核

| 用户口径 / 规则 | 本轮可核对证据 | 结论 |
| --- | --- | --- |
| 用开源、保证许可证、停下来问 | 设计稿来自用户自有仓库，走 API 只读下载；零复制 HTML / CSS / JS / 内嵌编码库；`Cargo.toml` / `Cargo.lock` / `vendor/` 零 diff，26 包 / 25 第三方 / 58 份 LICENSE / 309 行声明不变；097 零新增第三方 | 已证实 |
| `00:133` / `00:34` / `00:260` | 97 号 spec 360 字节逐字落盘（含「安袋百分比」笔误）；四份原文逐行校验复读（261 / 520 / 268 / 64 行） | 已证实 |
| `00:230` 联网核实 | `TZ='CST-8' date` → `Sun Nov 29 08:48:28 CST 2026`；GitHub API 实跑取回设计稿；`GET /git/ref/heads/main` RC=200 → `e6bb19b…`；085–097 零新增上游依赖 | 已证实 |
| `00:137` 接口终点 | 097 新增 1 个 `src/core/*.rs` 模块 + `mod.rs` / `boot.rs` 两处接线；`api::v1` 7 符号 / 4 条 `pub use` 不变（A246） | 已证实 |
| `00:245` 通过标记 | 存在已失败（E213–E390）、未证实（EQ / Q / 归位方案）、未启动（真实安装字节落盘 / UI 宿主绑定），不发通过标记 | 已证实 |
| `00:9.1` 连续未达通过 | 069 起连续未达通过，097 按 `00:248` 用户当轮明确指令覆盖，不中断但卡点逐条回显（D-097-1） | 已证实 |
| `00:207` 不凑条目 | 097 首跑 FAILED 与注入假 OK 按既有 A180 / A264 / A241 / A270 处置，防错清单零改动 | 已证实 |

## A249 形态

97 号 spec 落盘后 `python3 scripts/delivery_guard.py` 首跑 `DELIVERY_GUARD_FAIL reason=missing docs/records/round-097-full-readback.md`。不删 spec 规避守卫、不改守卫断言，补齐 097 readback / decision / verification / demo 后复跑 OK，FAIL 原样留痕。按 A268，G2 四份原文与 SHA-256 表齐，G3 的 `## 2` / `## 9` / `## 10` 三个锚点一次排对。
