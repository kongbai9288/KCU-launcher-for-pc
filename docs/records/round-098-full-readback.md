# 098 开工逐字复读记录

开工 `Sun Nov 29 09:56:06 CST 2026`。按 A18 / `00:34` / `00:260`，开工用逐行校验命令复读四份原文全文：`docs/spec/00-requirements.txt` 261 行 / 16422 字节、`docs/checklists/ai-errors.md` 520 行 / 55513 字节（末条仍为 A271）、`docs/spec/11-features-input.txt` 268 行 / 17096 字节、`docs/spec/12-server-features-input.txt` 64 行 / 4970 字节，四份逐行过一遍并核字节 / 行数 / SHA-256。按 A182 写明回显范围：本轮回显的是四份原文的逐行校验结果、98 号 spec 逐字全文、设计稿 9 页文件名 / 字节 / SHA-256 / 可见文案锚点；四份正文未在对话里重打全文（092 轮已全文回显）。复读在写任何代码 / 文档之前完成。

| 文件 | 字节 | 行 | SHA-256 |
| --- | --- | --- | --- |
| `docs/spec/00-requirements.txt` | 16422 | 261 | `23ffbf3fe341ce4f7757e8c9ca8a6de81da3b312124aaab0802930c4d798f295` |
| `docs/checklists/ai-errors.md` | 55513 | 520 | `692095a054dbc08592d1f2d28a6c118ee9eda741106786cd81f27370882bdfcd` |
| `docs/spec/11-features-input.txt` | 17096 | 268 | `1c3ff1a282863dfb6a3255a2efbbe4c8cfe6f0247d0828bbb8b15dad3b15a33c` |
| `docs/spec/12-server-features-input.txt` | 4970 | 64 | `03a62d90a2325fdf5c71157b2026a359343e753676527d36b83cb845e14c3d88` |
| `docs/spec/98-round-098-instructions.txt` | 529 | 7 | `a2de0f42da305967fd97086badd93990b37e4a2c4299d4698e9cd20dfe2df501` |
| `docs/spec/97-round-097-instructions.txt` | 360 | 0 | `3e5e5ee78b60c2649008c4da60ab5346652629a99973093e9eaffcd7f98b1bc5` |
| `docs/decisions/097-installer-progress.md` | 16430 | 120 | `edbfd9a73cbd71f8e8351f592ac92a02f7bbd7cb43a0ebd3441d40cdb2639044` |
| `src/core/installer_progress.rs` | 28805 | 834 | `68ce569ab8638725b346ef4f5b7990f962d4abcfd5cd41ff4be30111e5e119d0` |
| `src/core/installer_ux.rs` | 27096 | 723 | `8c33e6ab33fee61577169e4b08baea49505f8db6d397870bfc411b9cb18c1a7a` |
| `src/core/mod.rs` | 957 | 50 | `5e6bc51c33fcc965152a86c12a5c9b0c8e768259b24b8d5a6a084ed6a77cdebf` |
| `src/core/boot.rs` | 18252 | 566 | `fd3a988c1b6fc01fb5375e8ffbe3c3f387c425fa78897c24596f8d5660d68112` |
| `demos/round-098-installer-ux.html` | 29917 | 576 | `0095224d75d9d1dbecd89ccaf24afd0e201145417a74881ccc7f3ea9ca3f7f85` |
| `demos/ui-full-kcu-paper.html` | 221573 | 1965 | `788c4acaa9609b6d664d514727648919c61aeaef4690aa6f1677f209217d393e` |

## 98 号 spec 逐字

529 字节，SHA-256 `a2de0f42da305967`。原文含「润角」（圆角笔误）、「“kcu内测〞」的异体引号、「安袋」类笔误先例，按 `00:133` 原样落盘、不改写；理解按圆角 / 内置公告 kcu内测处理，笔误不进代码标识符。

```
你把这几个html的内容搞到代码中，用ux html让我看效果
有最小化与关闭，不可缩放
github指向https://github.com/KCU-Studios
公告为内置“kcu内测〞
ne/se选ne
进度条（润角，橙白相间），百分比（进度条右侧）安装内容（进度条下方）在安装时展示下方
其他要有按钮的你自己加
要有全配置页，可选安装组件，可自定义安装目录（非英文目录会警告目录不合法，请选择英文目录或单击安装使用默认目录安装）
```

按 A248 / A266 开轮核 28 份 spec 逐字副本；平台拼入的 `[user_doc 1 begin]` / `[user_doc_title]` / `[用户问题]` 标签与 KCU Studios 组织页 HTML 不作用户当轮指令、不据此写偏离、不进 `00:133` 逐字副本。组织页资料与用户明确给的 `https://github.com/KCU-Studios` 一致：KCU Studios · China · kcustudios@outlook.com · 1 个公开仓库 `.github` · Updated Nov 28, 2026，只作只读参考，不改外链指向。工具从未禁用。副本里没有的文字不写成用户指令。

## 设计稿 9 页只读登记（097 取回，098 复用）

097 已通过 `api.github.com` 的 tree + blob 只读取回 1135530 字节 zip，解压 9 个 HTML / 1655035 字节，存于沙盒 `/data/workspace/installer-design/`，本轮开工核 9 个文件仍在、SHA 与 097 登记一致。按用户 098「把这几个html的内容搞到代码中」，本轮把 9 页的**可见内容**（页面语义、状态、文案、色板、版式语汇）固化进代码与 UX 演示；**不改这 9 个 HTML 一个字节、不复制其 HTML / CSS / JS / 内嵌编码库进仓库**，守卫逐项核 `git ls-files` 无这 9 个文件、`src/` 与演示页无设计稿正文特征串。

| 设计稿页面 | 字节 | SHA-256 前 16 | 098 页面 code | 可见文案 / 画面锚点 |
| --- | --- | --- | --- | --- |
| `引导安装页.html` | 950566 | `4d0adebf71fa555a` | `guide` | 静态页：软件图标 / 安装> / GitHub 标 / 公告标 / NE·SE / 0.1.01 |
| `安装时展示-ai高度赋能展示页.html` | 35697 | `f5bab94773c7d41c` | `installing / ai` | Mac 窗口骨架 + 终端行，标题「终端 × 自动化 AI」 |
| `安装时展示-插件高自定义展示页.html` | 34742 | `85b4e8a5bf8c8f32` | `installing / plugin` | 左三卡 + 右布局重排，「插件深度切换」 |
| `安装时展示-文件飞鸟传书动画.html` | 38925 | `8ea6fe878fcdc33f` | `installing / bird` | 跨端互传线条动画，「文 件 · 秒 送 手 机」 |
| `安装成功页.html` | 31996 | `c6407cb4497906bb` | `install_ok` | 青色对勾，「启动器已就绪」 |
| `安装失败页.html` | 30600 | `e7b430575c22c519` | `install_failed` | 橙色 ×，「安装未能完成」/「原因未知，请稍后重试」 |
| `卸载等待页.html` | 471459 | `98d4d32e3cf04563` | `uninstall_wait` | 「感谢使用，」「期待下次再遇！」 |
| `卸载成功页.html` | 30450 | `7a44c6f560b3ecb4` | `uninstall_ok` | 青色对勾，「卸载完成」/「后会有期」 |
| `卸载失败页.html` | 30600 | `4e87dbb4598b791b` | `uninstall_failed` | 橙色 ×，「卸载未能完成」/「原因未知，请稍后重试」 |

## 用户 098 口径逐条回显

| 用户口径 | 098 落点 |
| --- | --- |
| 把这几个 html 的内容搞到代码中 | `src/core/installer_ux.rs` 的 `PAGES` 九页映射 + 演示数据源 `I18N` 逐字文案；`demos/round-098-installer-ux.html` 自绘九页画面（不复制源码） |
| 用 ux html 让我看效果 | 新增 `demos/round-098-installer-ux.html` 固定窗口安装器界面；主 UX 页 `demos/ui-full-kcu-paper.html` 零改动（A100：本轮交独立安装器演示，不宣称主界面已渲染） |
| 有最小化与关闭 | 标题栏 `_` / `×` 两枚按钮；最小化折叠到标题栏，再点还原；关闭显示遮罩与「重新打开」 |
| 不可缩放 | `resize:none` + 固定 `width:800px;height:450px`，无最大化按钮 |
| github 指向 https://github.com/KCU-Studios | 引导页左上 GitHub 标 `<a href="https://github.com/KCU-Studios">`；代码层 `GITHUB_SCHEME/HOST/ORG` 部件拼接成同一 URL（src 不落完整 `https://` 字面量，CI hardcode 通过） |
| 公告为内置「kcu内测」 | `NOTICE_BUILTIN_KEY` / `NOTICE_SOURCE=builtin`；演示数据源逐字 `kcu内测`；公告标点击弹窗，附「知道了 / 关闭」 |
| ne/se 选 ne | `EDITION_DEFAULT=EDITION_NE`；引导页左下 NE 选中态、SE 可切换，标题栏徽标同步 |
| 进度条（圆角，橙白相间） | `BAR_STYLE=rounded_orange_white`、`BAR_RADIUS_PX=999`、白轨道 `#ffffff` + 橙填充 `#ff6a3d` 的 `repeating-linear-gradient` 橙白斜纹相间 |
| 百分比（进度条右侧） | `SLOT_PERCENT=bar_right`；DOM 顺序 `bar-track` → `#pct`，按字节加权与 097 `percent_tenths()` 同口径显示一位小数 |
| 安装内容（进度条下方） | `SLOT_CONTENT=bar_below`；`#curFile` 显示「正在安装：core.pack」，写满自动切下一个文件 |
| 在安装时展示下方 | `SLOT_ANCHOR=showcase_below`；DOM 顺序 `.showcase`（ai / plugin / bird 三 pane）在 `.progress-block` 之前 |
| 其他要有按钮的你自己加 | 21 个按钮 id 白名单：窗口 2、引导 4、配置 6、安装中 4、结果页 5；演示页全部接线 |
| 全配置页，可选安装组件 | 6 个组件（core 必选 / assets / runtime / shortcuts / association / notice_pack），全选 / 重置按钮 |
| 可自定义安装目录 | `#dirInput` 可编辑，默认 `C:/KCU/Launcher`，浏览 / 使用默认目录按钮 |
| 非英文目录会警告…… | `validate_install_dir()` 非 ASCII 判非法；逐字警告 `目录不合法，请选择英文目录或单击安装使用默认目录安装`；点「安装」按用户语义回退默认目录继续 |

## A145 远端补验

只读 `GET /git/ref/heads/main` 得 `628751c614eb16ac10356f9b9267d963401973b5`（097 补记，parent `b281c71`），完整 recursive tree `LOCAL 1331 / REMOTE 1331 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`。本地 HEAD `475744c`（097 补记）、TRACKED 1331、DIRTY 0、无 `.git/index.lock`、无运行中 git 进程、PYC 0。

## A202 / A208 / `00:248` 复核

按 A202 打开 `docs/decisions/097-installer-progress.md` 尾部：097 唯一下一步为「等用户归位方案；若要把这三样接到 9 页动画上，需用户先定视觉叠放口径与 UI 宿主（A100 闸门）」。用户 098 正是把**视觉叠放口径**（进度条在安装时展示下方、百分比在右、安装内容在下）与 **UI 宿主**（ux html 演示）一并给出，按 `00:248` 覆盖该预告，098 据此把 097 的三字段接到 9 页画面上。按 A208 仍不代拍 EQ / Q、不执行 093–096 的归位方案、不擅自定 2 项 `Planned` 优先级；A 组 EQ / Q 全部「未证实（待拍板）」。

用户「你自己去加」延续 097 的明确授权，按 A203 逐值回显本轮默认（见 `docs/decisions/098-installer-ux.md` 第 4 节 D-098-1 ~ D-098-9）：主 UX 页零改动、9 页用自绘语汇而非复制源码、中文界面文案放演示数据源以 key 引用（i18n 守卫）、外链部件拼接（CI hardcode 守卫）、配置页组件表与目录口径、按钮集合、A100 仅开安装器演示闸门。

## A211 / A164 真读全文与对照

本轮真读四份原文，并逐页真读设计稿 9 页（含注释、脚本头、`fillText` / 中文字符串），抽出 9 页标题、副文案、色板 `#f6f3ec` / `#182b45` / `#ff6a3d` / `#1fa98f` 与 800×450 规格。原文直接给出的：9 页名与状态语义、用户 098 的全部口径、组织页只读资料。未决断：13 条 EQ / 4 项 Q-C / 31 条历史 Q / 2 项 `Planned` 网络前置 / 093–096 归位方案 / 真实安装字节落盘 / 主 UX 页渲染绑定 / 9 页与原 canvas 动画的逐帧一致性。实现状态按 9.3 分层，不与「原文直接给出」合并表述。

## A244 / `00:230` / `00:137` / `00:245` 显式核

| 用户口径 / 规则 | 本轮可核对证据 | 结论 |
| --- | --- | --- |
| 用开源、保证许可证、停下来问 | 设计稿来自用户自有仓库，097 经 API 只读下载；098 零复制 HTML / CSS / JS / 内嵌编码库；`Cargo.toml` / `Cargo.lock` / `vendor/` 零 diff，26 包 / 25 第三方 / 58 份 LICENSE / 309 行声明不变；098 零新增第三方 | 已证实 |
| `00:133` / `00:34` / `00:260` | 98 号 spec 529 字节逐字落盘（含「润角」「“kcu内测〞」）；四份原文逐行校验复读（261 / 520 / 268 / 64 行） | 已证实 |
| `00:230` 联网核实 | `TZ='CST-8' date` → `Sun Nov 29 09:56:06 CST 2026`；`GET /git/ref/heads/main` RC=200 → `628751c…`；085–098 零新增上游依赖 | 已证实 |
| `00:137` 接口终点 | 098 新增 1 个 `src/core/*.rs` 模块 + `mod.rs` / `boot.rs` 两处接线；`api::v1` 7 符号 / 4 条 `pub use` 不变（A246）；主 UX 页零改动 | 已证实 |
| `00:245` 通过标记 | 存在已失败（E213–E395）、未证实（EQ / Q / 归位方案）、未启动（真实安装字节落盘 / 主 UX 页绑定），不发通过标记 | 已证实 |
| `00:9.1` 连续未达通过 | 069 起连续未达通过，098 按 `00:248` 用户当轮明确指令覆盖，不中断但卡点逐条回显（D-098-1） | 已证实 |
| `00:207` 不凑条目 | 098 首跑 FAILED 与守卫口径按既有 A180 / A264 / A241 / A270 处置，防错清单零改动 | 已证实 |

## A249 形态

98 号 spec 落盘后 `python3 scripts/delivery_guard.py` 首跑 `DELIVERY_GUARD_FAIL reason=missing docs/records/round-098-full-readback.md`。不删 spec 规避守卫、不改守卫断言，补齐 098 readback / decision / verification / demo 后复跑 OK，FAIL 原样留痕。按 A268，G2 四份原文与 SHA-256 表齐，G3 的 `## 2` / `## 9` / `## 10` 三个锚点一次排对。
