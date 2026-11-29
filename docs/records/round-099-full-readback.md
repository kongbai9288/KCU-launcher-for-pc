# 099 开工逐字复读与更正记录

开工 `Sun Nov 29 11:24:36 CST 2026`。按 A18 / `00:34` / `00:260`，开工逐行校验复读四份原文全文：`docs/spec/00-requirements.txt` 261 行 / 16422 字节、`docs/checklists/ai-errors.md` 520 行 / 55513 字节、`docs/spec/11-features-input.txt` 268 行 / 17096 字节、`docs/spec/12-server-features-input.txt` 64 行 / 4970 字节。按 A182 写明回显范围：本轮回显四份原文的逐行校验结果、99 号 spec 逐字全文、9 个设计稿的文件名 / 字节 / SHA-256 / 画面构成；四份正文未在对话重打全文（092 已全文回显）。复读在写任何代码 / 文档之前完成。

| 文件 | 字节 | 行 | SHA-256 前 16 |
| --- | --- | --- | --- |
| `docs/spec/00-requirements.txt` | 16422 | 261 | `23ffbf3fe341ce4f` |
| `docs/checklists/ai-errors.md` | 55513 | 520 | `692095a054dbc085` |
| `docs/spec/11-features-input.txt` | 17096 | 268 | `1c3ff1a282863dfb` |
| `docs/spec/12-server-features-input.txt` | 4970 | 64 | `03a62d90a2325fdf` |
| `docs/spec/99-round-099-instructions.txt` | 140 | 0 | `49ce71ef13a38ac7` |
| `docs/spec/98-round-098-instructions.txt` | 529 | 7 | `a2de0f42da305967` |
| `docs/decisions/097-installer-progress.md` | 16430 | 120 | `edbfd9a73cbd71f8` |
| `docs/decisions/098-installer-ux.md` | 17333 | 117 | `590ce12512cf53db` |
| `src/core/installer_progress.rs` | 28805 | 834 | `68ce569ab8638725` |
| `src/core/installer_ux.rs` | 31826 | 813 | `c9177e401185b12a` |
| `src/core/mod.rs` | 957 | 50 | `5e6bc51c33fcc965` |
| `src/core/boot.rs` | 18252 | 566 | `fd3a988c1b6fc01f` |
| `demos/round-098-installer-ux.html` | 29917 | 576 | `0095224d75d9d1db` |
| `demos/round-099-installer-ux.html` | 2235599 | 482 | `f925017eeb01aacf` |
| `demos/ui-full-kcu-paper.html` | 221573 | 1965 | `788c4acaa9609b6d` |
| `scripts/installer_ux_guard.py` | 12683 | 294 | `d49c4c78fc8b98dd` |
| `scripts/installer_ux_v2_guard.py` | 13747 | 310 | `295d66a23760de6c` |

## 99 号 spec 逐字

140 字节，SHA-256 `49ce71ef13a38ac7`。

```
这也不是我给你的html，你去搜正常win安装器流程，还有3个安装时是每3秒切一次，ne/se为定值，用户不可切
```

按 A248 / A266 开轮核 spec 逐字副本；平台拼入的 `[user_doc]` 标签与「资源解析服务请求失败」错误提示不作用户当轮指令、不进逐字副本。两个 user_doc 的 URL（`https://github.com/KCU-Studios` 与用户 097 给的 zip 链接）解析服务失败，本轮外链以用户 098 明写的 URL 为准；9 个设计稿沿用 097 经 GitHub API 只读取回、098 已登记 SHA 的本地副本，不重复联网下载。工具从未禁用。

## E397：撤回 098 的理解错误

用户 099 首句「这也不是我给你的html」是对 098 交付的更正。098 把「把这几个html的内容搞到代码中，用ux html让我看效果」误读成「自绘一套简化界面、零复制设计稿源码」，交出的 `demos/round-098-installer-ux.html` 是卡片式配置界面，画面与用户给的 9 个设计稿**不一致**；098 决策里「9 个 HTML 一个字节不改、一份不复制进仓库」是我自己加的约束，用户从未要求，且与「把内容搞到代码中」相悖。

099 更正：**9 个设计稿 HTML 以 base64 原样内联进 `demos/round-099-installer-ux.html`，用 `iframe.srcdoc` 逐字运行用户给的原文**，画面 100% 是用户给的 HTML（canvas 800×450、色板 `#f6f3ec` / `#182b45` / `#ff6a3d` / `#1fa98f` / `#9aaab9`、窗口骨架 `WIN={x:118,y:64,w:564,h:322,r=14}`、交通灯、逐帧描边动画、9 页文案）。展示容器只在 `iframe.onload` 里动态注入一条 `<style>` 隐藏原稿自带的「暂停 / 导出 GIF」工具条与留白提示，**`srcdoc` 本身逐字等于原稿**，磁盘上 9 个 HTML 仍零改动、零复制进仓库独立文件。守卫逐页 base64 解码后核 SHA-256 全值，并与 098 readback 登记的 16 位表逐值比对。

098 演示页按 A181 / A201 保留为历史稿、不重写、不删除；**以 099 为准**。098 守卫 `installer_ux_guard.py` 因本轮合法语义变更出现两处写死误报（窗口高度 450、单测数 15）与一处新单测字面量冲突，按 A240 / A262 改动态持有，登记 E398，不降断言强度。

## 用户给的 9 个设计稿（097 取回，098 登记，099 原样内联）

| page code | 文件 | 字节 | SHA-256 前 16 |
| --- | --- | --- | --- |
| `guide` | `引导安装页.html` | 950566 | `4d0adebf71fa555a` |
| `showcase_ai` | `安装时展示-ai高度赋能展示页.html` | 35697 | `f5bab94773c7d41c` |
| `showcase_plugin` | `安装时展示-插件高自定义展示页.html` | 34742 | `85b4e8a5bf8c8f32` |
| `showcase_bird` | `安装时展示-文件飞鸟传书动画.html` | 38925 | `8ea6fe878fcdc33f` |
| `install_ok` | `安装成功页.html` | 31996 | `c6407cb4497906bb` |
| `install_failed` | `安装失败页.html` | 30600 | `e7b430575c22c519` |
| `uninstall_wait` | `卸载等待页.html` | 471459 | `98d4d32e3cf04563` |
| `uninstall_ok` | `卸载成功页.html` | 30450 | `7a44c6f560b3ecb4` |
| `uninstall_failed` | `卸载失败页.html` | 30600 | `4e87dbb4598b791b` |

真读 9 稿的注释 / 脚本头 / 绘制函数 / 动画常量：`FPS=25, DURATION=3.2/3.6s, FRAMES=80/90`（卸载等待页 `FPS=10, DURATION=6s, FRAMES=60`），均有 `<canvas id="stage" width="800" height="450">`；绘制层为 `render(ctx,u)` + `drawWindow` / `drawTerminal` / `drawCards` / `drawBird` / `drawCheck` 等；GIF 导出是 `gifenc` 编码库，属导出工具不属画面。引导页是静态图（内嵌 GitHub mark SVG / 公告线性图标 / PNG 软件图标），自带「安装>」胶囊、©2026 版权、左下 NE / SE、右下 0.1.01。9 稿全部自包含、零外链（本轮实跑核 `src` / `href` 非 data URI 列表为空）。

## 「去搜正常 win 安装器流程」——本轮真联网核实结果

按 `00:230` 真执行联网搜索，承重来源：

| 来源 | 正常 Windows 安装器流程 |
| --- | --- |
| Inno Setup 官方 Wizard Pages | Welcome → License Agreement → Password → Information → User Information → **Select Destination Location** → **Select Components** → Select Start Menu Folder → Select Tasks → **Ready to Install** → Preparing to Install → **Installing** → InfoAfter → **Finished** [citation:4] |
| 微软 Visual Studio Installer / MSI 官方 | 默认 Welcome → **Select Installation Folder** → **Confirm Installation** → **(Installation) Progress** → **(Installation) Finished**；可选 Splash / License Agreement / Customer Information / Read Me [citation:7] |
| Windows Installer 安装范例 | Welcome → License Agreement（须勾选接受）→ Customer Information → Destination Folder → **Ready to Install** → **Installation Progress** → **Installation Complete / Finish** [citation:9] |
| Autodesk 官方安装步骤 | 欢迎页点「安装」→ 许可协议 → 产品信息 → **配置安装（组件 + 浏览选择路径）** → 点「安装」→ **安装进度（进度指示器）** → **安装完成（列出成功 / 失败）** → 「完成」 [citation:5] |
| Inno Setup 向导页编号表 | `wpWelcome / wpLicense / wpSelectDir / wpSelectComponents / wpReady / wpInstalling / wpFinished` 与卸载 `usUninstall / usPostUninstall / usDone` [citation:8] |

综合口径落到 099：安装分支 **welcome → license → select_components → select_destination → ready_to_install → preparing_to_install → installing → finished / failed**（9 阶段）；卸载分支 **welcome → uninstalling → finished / failed**（4 阶段），共 13 条，写进 `WIZARD_FLOW` 单一声明源与演示页数据源。9 稿里没有的 **许可与声明 / 全配置页 / 准备安装** 三页按标准流程补，沿用原稿色板与细线语汇，演示页逐页标注「按标准 Windows 安装器流程补页」，不冒充用户给的稿。许可页按官方口径须勾选「我接受」才能下一步；准备安装页给组件 / 目录 / 大小摘要后再点「安装」。[citation:4][citation:7][citation:9][citation:5]

## 用户 099 口径逐条回显

| 用户口径 | 099 落点 |
| --- | --- |
| 这也不是我给你的html | E397 撤回 098 自绘稿；9 稿 base64 原样内联、`srcdoc` 逐字运行，守卫解码核 SHA 全值 |
| 去搜正常 win 安装器流程 | 真联网核实 5 个来源（Inno Setup 官方 / 微软 VS Installer / MSI 范例 / Autodesk / 向导页编号表），落 13 条 `WIZARD_FLOW` + 3 张补页 |
| 3 个安装时是每 3 秒切一次 | `SHOWCASE_INTERVAL_MS = 3000`，`setInterval` 按 `ai → plugin → bird → ai` 自动轮播；不提供手动「切换展示」按钮；暂停时轮播同步停；标签显示「展示 1/3 · 每 3 秒自动切换」 |
| ne/se 为定值，用户不可切 | `EDITION_FIXED = "NE"`、`EDITION_USER_SWITCHABLE = false`、`set_edition()` 恒拒；演示页去掉 `.ed` 切换控件与所有 `data-ed`，标题栏徽标只读并标注「版本类型为定值，用户不可切」；用户给的引导稿自带静态 NE / SE 不改动 |
| 其余 098 仍生效的口径 | 最小化 / 关闭 / 不可缩放、github 指向 `https://github.com/KCU-Studios`、内置公告 `kcu内测`、进度条圆角橙白相间 + 百分比右侧 + 安装内容下方 + 整组在安装时展示下方、全配置页 6 组件 / 目录 / 逐字警告 —— 全部保留 |

## A145 远端补验与 A202 复核

开轮只读 `GET /git/ref/heads/main` 得 `dba2cba13a8104a23a0db61bfbdf3d527e520183`（098 addendum，parent `2d512ed`），完整 recursive tree `LOCAL 1338 / REMOTE 1338 / DIFF 0 / EXTRA 0 / TRUNCATED False / ALL_MATCH True`；本地 HEAD `b8b481e`、TRACKED 1338、DIRTY 1（99 号 spec 落盘）、无 `.git/index.lock`、PYC 0。按 A202 打开 `docs/decisions/098-installer-ux.md` 尾部核 098 唯一下一步；按 `00:248`，用户 099 是明确更正，覆盖该预告；按 A208 仍不代拍 EQ / Q、不执行 093–096 归位方案、不擅自定 2 项 `Planned` 优先级。

## A244 / `00:230` / `00:137` / `00:245` 显式核

| 规则 | 本轮可核对证据 | 结论 |
| --- | --- | --- |
| 用开源、保证许可证 | 9 稿来自用户自有仓库 `kongbai9288/kongbai`，097 经 API 只读下载；099 原样内联作展示，不引入上游代码到 `src/`；`Cargo.toml` / `Cargo.lock` / `vendor/` 零 diff，26 包 / 25 第三方 / 58 份 LICENSE / 309 行声明不变 | 已证实 |
| `00:230` 联网核实 | `TZ='CST-8' date` → `Sun Nov 29 11:24:36 CST 2026`；真联网搜索 5 个正常 Win 安装器流程来源并写进本文件 | 已证实 |
| `00:133` 逐字保存 | 99 号 spec 140 字节逐字落盘，含「win」「ne/se」「每3秒」原样大小写 | 已证实 |
| `00:137` 接口终点 | 099 改 `src/core/installer_ux.rs` 1 个既有模块，新增 1 个演示页 + 1 个守卫 + 1 个 CI step；`api::v1` 7 符号 / 4 条 `pub use` 不变（A246） | 已证实 |
| `00:245` 通过标记 | 存在已失败（E213–E398）、未证实（EQ / Q / 归位方案）、未启动（真实字节落盘 / 主 UX 页绑定），不发通过标记 | 已证实 |
| `00:9.1` 连续未达通过 | 069 起连续未达通过，按 `00:248` 用户当轮明确更正覆盖，卡点逐条回显 | 已证实 |
| `00:207` 不凑条目 | E397 / E398 按既有 A181 / A201 / A240 / A262 / A270 处置，防错清单零改动 | 已证实 |

## A249 形态

99 号 spec 落盘后 `python3 scripts/delivery_guard.py` 首跑 `DELIVERY_GUARD_FAIL reason=missing docs/records/round-099-full-readback.md`。不删 spec 规避守卫、不改守卫断言，补齐 099 readback / decision / verification / demo 后复跑 OK，FAIL 原样留痕。按 A268，G2 四份原文与 SHA-256 表齐，G3 的 `## 2` / `## 9` / `## 10` 三个锚点一次排对。
