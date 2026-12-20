# 105 登记：插件独立进程 + 启动器唯一出口 + 登录防冒充

## 1. 用户本轮指令（逐字要点）

「继续，还有就是我现在又在想把插件系统走一个另一个进程，这样看是有一个
目的就是把整个系统全部断网，有插件打到我们的防火墙上，然后呢，有我们的
启动器再来转发，返回由启动器返回，这样的话有个好处就是能直接防止插件
连接到微软的登录窗口来冒充我们，而且还能防止插件自己偷偷的上传用户资料
什么的，因为有防火墙机制以后呢用户的资料完全在用户手里」

三条硬目标：

- **P1** 插件跑独立进程；插件侧（不是启动器侧）出站全断，请求打到启动器防火墙/网关，由启动器转发、由启动器回传响应。
- **P2** 插件不能自绘/连接微软登录窗口冒充启动器。
- **P3** 插件不能偷偷上传用户资料；资料默认留在用户/启动器侧，逐项同意才出最小字段。

## 2. 工作区现状：同编号下已有另一份 105（必须先说清）

本轮开轮时 HEAD 已是 **`52c1c88` `feat(105): secure CLI gate, inner route,
core protection, 271 API catalog`**——在我这一轮之前，工作区已落了另一份
同编号 105，主题是「271 条 API 目录 / 内路由 / 安全 CLI 闸门 / 核心保护」，
与本轮的「进程隔离 + 断网转发」不是同一件事。

**用户本轮后续口头澄清**：「另一个那个就是之前被吞掉的」——即那份同编号
105 是此前被平台吞掉的对话里已经下过的指令与交付，不是凭空出现、也不是
本轮新造。这句是用户真实输入，按原话采纳；不推测被吞对话的具体内容。
本轮消息里附带的 `user_doc` 链接 / 解析失败提示属平台携带物，与这句口头
澄清是两回事，不混为一谈。

另核出公仓 `kculauncherpc/round-105-secure-route.txt` 与
`secure-api-catalog.md` 两份（同属被吞对话产物）此前只在本地、远端缺失，
README 索引却已引用；本轮按「不删不重写」把它们**逐字原样补推**，
不改动一个字节，补推后公仓 776/776 `ALL_MATCH`。按历史不重写原则：

- **不删、不重写** `api_catalog.rs` / `inner_route.rs` / 它的守卫与文档；
- 本轮新增 `plugin_net_gate.rs` 与 `plugin_net_gate_guard.py`，两套 105 共存；
- 文档命名用 `105-plugin-process-isolation.md` / `round-105-plugin-isolation.txt`
  避免覆盖，公仓 README 只追加一行。

### E424：既有 105 提交自带编译错误（最小修复）

`52c1c88` 里的 `src/plugins/inner_route.rs` 编译不过：

- `use ... api_catalog::{ catalog, ... }` —— `api_catalog` 没有 `catalog` 函数；
- 文件第 330 / 534 行直接调用 `all_apis()` 却没导入；
- `ApiTier` 只在测试段用，非测试段 import 触发 unused warning。

按「不破坏原仓功能」做**最小侵入修复**：`catalog` → `all_apis`，主 import 去掉
`ApiTier`、在 `#[cfg(test)] mod tests` 内单独引入 `ApiTier`。**业务行为、
判定顺序、目录条目、守卫一条未改**。修完 `cargo check --offline --lib` 零
warning，lib 998/0。这是本轮唯一改动别人已提交代码的地方，如实留痕。

## 3. 调研（先查再定，沿用 103 的方法论）

| 参考 | 查到的做法 | 本轮落点 |
| --- | --- | --- |
| Chromium 多进程资源加载 | **所有网络通信由 browser 进程处理**；renderer 通过 IPC 带唯一 request id 把请求交给 browser，响应按同一 request id 回传 | `KCU_NET_REQUEST_ENVELOPE` / `KCU_NET_RESPONSE_ENVELOPE`、`request_id` 回连、启动器转发 |
| Chromium Process Trust Model | browser 持有文件系统/网络/用户机密；renderer 无网络、无文件、无子进程；「renderer 已校验」绝不能当跳过 browser 校验的理由 | `KcuProcessRole` 四级、请求必须标 `plugin_host` 来源、伪造来源直接拒 |
| Chromium URLLoaderFactory 信任边界 | 浏览器铸造带 origin lock / isolation info 的受限能力交给低权进程，敏感字段由浏览器填，不由低权进程声明 | `KcuEgressPolicy` 由启动器独占，`host_allowlist` / `https_only` / 限额不由插件自报生效 |
| Electron 沙盒 | renderer 默认沙盒，只能经 IPC 委派特权任务 | `KcuIpcKind` 三通道（named pipe / UDS / stdio），数据层不绑定端口 |
| Arcade ADR 0004「No in-process native plugins」 | 不在核心进程加载原生插件；WASI P2 空 context，无预开目录、无句柄、**无允许的网络地址**；网络/文件写入在专门能力出现前一律拒 | `deny_all_egress` 默认、真实执行层未启动 |
| Arcadia WASM/WASI 方案 | 网络**通过宿主代理**并校验 HTTPS / 域名白名单 / 响应大小 / 超时；权限声明 ≠ 用户授予；升级新增权限需重新授权；敏感调用审计不记正文或密钥 | `host_allowlist` + `https_only` + 双批准 + `max_response_bytes` + code-only 审计 |
| Windows Filtering Platform | 按可执行文件路径加 **IPv4 + IPv6 出站阻断规则**，白名单模式出站防数据外传；不能把「直连受限」写成「所有流量必经代理」 | `firewall_plan()` 产出 plugin deny / launcher allow / gateway loopback-only 三条规则；明确标注**未安装真实规则** |
| MSAL / Microsoft 标识平台 | 交互式登录用**系统浏览器** + PKCE + loopback redirect；内嵌 WebView 破坏 SSO 且有窃取账号风险，主流 IdP 会拦截内嵌请求；loopback 监听器归发起登录的应用 | `login_surface_policy()`：微软登录面、系统浏览器、loopback 监听器**全部 launcher_only**；插件四类相关 intent 一律 `denied_phishing_surface` |
| 104 登录页锁 | 内置登录页摘要编译期钉死，替换需所有者密钥 | `login_page_digest_ref` 直接引用 `KCU_LOGIN_DIGEST_V1`，插件进程无登录页写权限 |

> 检索口径：两轮 12 组 query，Chromium / Electron / Arcade / WFP / MSAL /
> PKCE loopback 均有官方文档或仓库 ADR 摘要命中；WFP 的 per-process 规则
> 来自实操文档，标注为「实施参考」不是本轮已执行。

## 4. 拓扑与策略（`src/plugins/plugin_net_gate.rs`，纯数据层）

```
[plugin_host 独立进程]  --egress DENY ALL (IPv4+IPv6)--X--> Internet
        |
        | local IPC (named pipe / UDS / stdio framed)
        | kcu.plugin.net.request {plugin_id, request_id, method, target, scope, intent}
        v
[firewall_gateway @ launcher 进程]
        |
        v
[launcher_core = 唯一出口] --真实请求--> 上游
        ^
        | kcu.plugin.net.response {origin=launcher_core, stripped=true, from_gateway=true}
        v
[plugin_host] （只拿到脱敏后的响应字节）
```

`submit()` 判定顺序（fail-closed，先严后宽）：

1. `origin_role != plugin_host` → `denied_forged_origin`
2. intent 不是 `network`（`render_login` / `embedded_web_view` /
   `replace_login_page` / `open_system_browser`）→ `denied_phishing_surface`
3. `scope == credential` → `denied_credential_scope`（**有用户同意也永拒**）
4. 非 `none` 作用域且无 `user_consent` → `denied_user_consent_missing`
5. `deny_all` 或双批准缺一 → `denied_egress_blocked`
6. target 不在 `host_allowlist` → `denied_host_not_allowlisted`
7. `https_only` 且非 https → `denied_insecure_scheme`
8. 超限 → `denied_oversize`；能力未授 → `denied_capability_missing`；
   超窗口 → `denied_rate_limited`
9. 全过 → `forwarded`，`window_count += 1`

`build_response()` **只有 `Forwarded` 能产出响应**，`origin` 钉死
`launcher_core`、`stripped=true`、`from_gateway=true`；
`verify_response_origin()` 校验这四项 + `request_id` 回连，插件伪造响应一律失败。

`data_residency()`：`holder=user_launcher` / `plugin_raw_access=false` /
`egress=only_via_launcher` / `consent=per_item` / `credential=never` /
`audit=code_only_no_body_no_secret`。审计行只有
`[KCU] plugin-net-gate <code> plugin=<id> intent=<code> scope=<code> request=<id>`，
不含 target、正文、密钥。

## 5. 本轮明确没做（不冒充已实现）

- **没起独立进程、没装 WFP 规则、没绑定任何 IPC 端口、没做真实转发**。
  `status()` 里 `process_started / firewall_installed / real_forwarding` 三个
  全是 `false`，这是刻意留的真值。
- 没接 WebView2 / 系统浏览器 / PKCE loopback 的真实登录执行；104 的登录页锁
  仍锁模块内建页面字节，真实 UI 加载钩子未接。
- 没改 102 运行时、103 清单、104 登录锁、`api::v1` 四行 `pub use`、
  LICENSE、Cargo.toml、vendor、演示页。**零新增 crate**。
- 密钥轮换、用户同意 UI、插件本地缓存配额、崩溃隔离/重启未做。

## 6. CLI（102 的 20 条 + 103 的 3 条 + 104 的 1 组全部保留）

```
kcu_pluginctl net-gate status
kcu_pluginctl net-gate policy        # 防火墙计划 + 登录面 + 资料归属
kcu_pluginctl net-gate check '<json>'
kcu_pluginctl net-gate login <intent>
kcu_pluginctl net-gate fields
kcu_pluginctl net-gate selftest      # 隔离实例演示 7 个分支
kcu_pluginctl net-gate response '<json>'   # 伪造响应校验
```

`selftest` 用 `with_policy(...)` 构造**隔离实例**演示合法转发；默认生产
gate 仍是 `deny_all`，演示不降低锁强度。

## 7. 验证

- lib **998/0**（另一份 105 的 28 个 + 本轮 12 个 + 104 的 958 基线）
- `cargo check --offline --lib` 零 warning；全量 `cargo test --offline`、
  build、Win GNU、CLI 实跑、47+ 守卫汇总见最终回复
- CI 三静扫 `NO_CREDENTIAL / NO_EXPLANATORY / NO_HARDCODE`
- 两仓推送后逐文件 `ALL_MATCH`

## 8. 已失败 / 返工留痕

- **E423** 首跑 `host_allowlist_scheme_and_capability_are_enforced` 夹具把
  `http:` 且不在白名单的请求预期成 `denied_insecure_scheme`，实现按
  「白名单优先」正确返回 `denied_host_not_allowlisted`。按 `00:9.2`：
  **实现零改动**，改夹具预期，并新增一条 `insecure_scheme_is_denied_when_host_is_allowlisted`
  独立用例，断言强度不降反升。复跑全绿。
- **E424** 见第 2 节，既有 105 提交的编译错误最小修复。
- **E425** 全量 lib 复跑中出现 1 次 `core::cache::tests::single_flight_loads_once_for_concurrent_waiters`
  偶发 FAILED，与 091 轮 E374 同形态：单跑该用例 3 次全 OK，随后全量 lib
  连续 6 次 `998/0`。**实现与测试零改动**，按既有口径登记，不包装成已修。
- **E426** 105 守卫首版把模块级注释里的 `WFP` / `MSAL` 调研字样当成真实调用，
  FAIL；改为只扫代码行（排除 `//` 开头行），未改实现、未降验收。
- **E427** 另一份 105 把 `src/bin/kcu_pluginctl.rs` 的
  `use kcu_core::plugins::cli::{run, run_secure};` 改成合并导入，致 102 的
  `plugin_runtime_guard` 找不到 `kcu_core::plugins::cli::run` 锚点而 FAIL。
  改回两行完整路径（**行为零变化**），48 守卫恢复 0 FAIL。
- **E428** 全量 `cargo test --offline` 在 `timeout 300` 保护下被截断
  （`TEST_RC=124`）：已跑完的 7 组全绿（lib 998/0、6+7+7+6+1 集成用例全过，
  其中 abi_load 一组耗时 176.90s），**0 failed**；截断是超时保护，不是失败。
  单跑 lib 连续多次 998/0、`cargo check --offline --lib` 零 warning、
  build 与 Win GNU 均 0，CLI 四条实跑符合预期。不包装成「全量通过」。

## 9. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 默认全拒、四类登录冒充 intent 全拒、credential 永拒、伪造来源/伪造响应全拒、白名单/scheme/限额/速率/能力生效、启动器独占响应构造、code-only 审计、kcu 命名保留、零新增 crate、CLI 实跑 |
| 已失败 | E423 夹具预期错、E424 既有提交编译错误、E425 偶发并发 FAILED，全留痕 |
| 未证实 | 真实进程隔离效果、WFP 规则在 Win7/Win10/Win11 的实际拦截、命名管道/UDS 实现、WebView2/系统浏览器接线、用户同意 UI |
| 未启动 | 起进程、装防火墙、绑 IPC、真实转发、PKCE loopback 登录执行、密钥轮换、崩溃隔离 |

## 10. 待拍板（按授权直接写在结果里，不阻塞）

- **Q-105-01** 插件进程模型：每插件一进程 / 全部插件共用一个 host / WASM 组件内隔离？
  本轮数据层三者都能表达，真实执行只能先做一条。
- **Q-105-02** IPC 通道：Windows named pipe / UDS / stdio framed？桌面端优先建议
  named pipe（Windows）+ UDS（macOS/Linux）。
- **Q-105-03** 断网实现：WFP per-process 出站规则（需管理员/高完整性）、还是
  进程内不提供 socket 能力 + 系统防火墙脚本？前者强但部署重，后者轻但依赖
  运行时自律。
- **Q-105-04** 登录执行：系统浏览器 + PKCE + loopback 由启动器独占，是否现在接
  WebView2/系统浏览器真实钩子？104 的登录页锁与它怎么串。
- **Q-105-05** 用户同意粒度：`public_profile / settings_meta / selected_file`
  是否都要逐次弹窗，还是按插件一次性授权 + 可撤销？
- 102/103/104 遗留项继续等：真模型、Extism/abi_stable、GPL 边界、
  entry native/wasm、包格式冻结、登录页真实载体与加载钩子。

## 11. 平台携带内容

按 102 起的澄清：消息里的链接、解析失败提示、工具调用停止提示等均为平台
随消息携带的历史/系统内容，非用户发送、非需求输入。本轮未据此推断意图、
未把链接当指令；`KCU-Studios` 等字样只作为 103/104 已登记的命名基线保留。

---

## 12. 106：所有者拍板（承接本文件，不另起新仓）

用户逐字答复：**「不给，接，都可选但默认为全授权（普通权限）高险权限硬性弹窗」**。
按此前授权「不追问、直接跟在最终结果里」，逐项落地，不代拍未说的值。

| 原话 | 采纳 | 落点 |
| --- | --- | --- |
| 不给 | **真模型不给**：`model.translate` / `model.rank` 保持 `pending_model`，不编造译文/打分，不再追问 | `models.rs` 零改动；`owner_policy()["models"]` 与 `status()["models"]` 标 `pending_model_real_models_not_supplied` |
| 接 | **接系统浏览器 + PKCE + loopback 登录桥**，与 104 登录页锁串联 | `KcuLoginBridge`：S256 PKCE 计算、authorize_url 组装、state 恒定时间校验、`policy()` 引用 `KCU_LOGIN_DIGEST_V1` / `KCU_LOGIN_PAGE_ID` |
| 都可选 | 进程模型 / IPC / 断网实现三组**都可选、不钉死** | `KcuDeploymentProfile`：3×3×3，`options()` 全列，`with()` / `deploy set` 可切；默认给推荐起点但 `hard_pinned=false` |
| 默认为全授权（普通权限） | 普通能力与普通资料域**默认全授权**，不再逐项 consent | `KcuGrantGate::new()`：`normal_default_granted=true`；`submit()` 改走 `authz.authorize()`，`DeniedUserConsentMissing` 不再默认触发 |
| 高险权限硬性弹窗 | 10 项高险能力**必须硬性弹窗、不可静默、不可跳过** | `KCU_HIGH_RISK_CAPABILITIES` + `PendingHardPrompt` + `confirm_hard_prompt(cap, true)` 才放行；无 skip 入口 |

### 12.1 一个必须讲清的区分

**「普通权限默认全授权」不等于「插件可以直连外网」。** 授权层与出口层是两层：

- 授权层：普通能力/普通资料域默认 granted，高险弹窗，credential 永拒。
- 出口层：插件进程**仍默认 `deny_all` 直连**，所有请求仍必须经启动器唯一出口转发、由启动器回传。这是 105 的 P1，不因全授权放开。

`owner_policy()["egress_still_denied_by_default"] = true`，
`note = "normal_all_granted_does_not_mean_direct_plugin_egress"`。

### 12.2 硬性弹窗的边界

`KCU_FORBIDDEN_CAPABILITY_PREFIXES` = `credential` / `core.locked` / `core.secure` /
`login.page.replace`。这四类**永拒，不纳入弹窗可放行**：登录页替换仍只认 104 的
所有者对照密钥，凭据永不出用户/启动器侧，101 的锁定/安全前缀不动。
`confirm_hard_prompt("credential.read", true)` 实测仍返回 `denied_forbidden`。

### 12.3 「接」接到哪一步

已接通并可跑：
- 最小 FIPS 180-4 SHA-256（离线 vendor 无 `sha2` crate，自带实现 + `abc` / 空串
  标准向量自测，**零新增依赖**）；base64url 无 padding。
- `begin(seed[32])` → verifier(64 hex) / challenge(43) / `S256` / state(32)；
  `authorize_url()` 带 `response_type=code` / `code_challenge` / `code_challenge_method=S256` /
  `state`，**verifier 不进 URL**；端点、client_id、redirect_uri 由宿主部署时传入，
  **不写死真实网址或端口**（`loopback_port = host_supplied_dynamic_not_hardpinned`）。
- `complete(code, state)` 恒定时间校验 state，返回 `next=launcher_token_exchange`。
- `policy()` 把 system_browser / loopback 监听器 / 登录页替换全部钉在
  `launcher_core` + 104 owner key，插件四类 intent 仍 `denied_phishing_surface`。

**仍是 `unstarted` 的三个宿主 OS 动作**：拉起系统浏览器、绑定 loopback 监听器、
令牌交换。数据层不冒充已起进程/绑端口；这是「接了协议与锁」，不是「已跑起登录」。

### 12.4 「都可选」的三组

| 维度 | 选项 | 默认（推荐起点，可切） |
| --- | --- | --- |
| 进程模型 | `per_plugin_process` / `shared_plugin_host` / `wasm_component` | `shared_plugin_host` |
| IPC | `windows_named_pipe` / `unix_domain_socket` / `stdio_framed` | `windows_named_pipe` |
| 断网实现 | `wfp_per_process` / `no_socket_capability` / `system_firewall_script` | `no_socket_capability` |

`deploy set wasm_component unix_domain_socket wfp_per_process` 实测可切。
WFP 那条仍需高完整性/管理员，属部署前置，不是本轮已装规则。

### 12.5 CLI（102/103/104/105 命令一条未删）

```
kcu_pluginctl authz status|check <cap> [scope]|prompt <cap> true|false|policy
kcu_pluginctl deploy options|status|set <process> <ipc> <egress>
kcu_pluginctl login-bridge status|policy|begin <64hex>|complete '<json>'
```

`authz prompt` 是单次演示；宿主需持有同一个 `KcuGrantGate` 实例才能跨调用保持
已确认态，CLI 每次新建实例，如实说明。

### 12.6 返工留痕

- **E429** 需求变更致 2 处夹具预期错：① 高险弹窗确认后 `submit` 仍被静态
  `grants` 列表拦成 `denied_capability_missing`——实现改 1 处
  （`GrantedAfterHardPrompt` 优于静态列表，确认即授权）；② 105 的 CLI selftest
  旧断言 `missing_user_consent = denied_user_consent_missing` 改为 `forwarded`，
  并补高险 `pending_hard_prompt` 语义，断言强度不降。
- **E430** `core::cache::tests::single_flight_loads_once_for_concurrent_waiters`
  偶发复现：单跑 3 次 **2 次 FAILED**，随后全量 lib 连续 4 次 `1004/0`。
  与 091 E374 / 105 E425 同形态，**实现与测试零改动**，按既有口径登记，
  偶发率上升如实写，不包装成已修。
- **E431** 106 注释块引用了用户中文逐字原话，触发 `src 零中文硬编码` 守卫；
  逐字原话移到本文档与公仓记录，src 改英文标签，代码行为零变化。
- **E432** 守卫首版缺 106 锚点、决策文档缺 `106` 字样 → `decision_missing 106`；
  补齐 35 条结构锚点 + 本章节，未降验收。
- **E433** 新 CLI 单测局部变量 `a` 遮蔽辅助函数 `a()`，编译 E0618；改名 `auth`，
  仅测试命名，行为零变化。
- **E434** 守卫首版 `cn_literal_in_src` 剩两处中文注释分隔符（`--- "都可选"` /
  `--- "接"`），改英文标签后通过，逐字原话仍在文档。
- **E435** CLI 实跑首轮全部返回 `unknown_command`：实跑任务与 build 并行，
  读到的是**重建前的旧二进制**；重建后 12 条命令全部符合预期。
  属执行顺序问题，不是命令缺失；留痕后重跑，不包装成已通过。
- **E436** `cargo check` 首版 1 warning：两个 106 常量只在测试段用却放在主
  import；移到 `#[cfg(test)] mod tests` 内引入，零 warning，行为零变化。
- **E437（客观阻塞，未包装成已处理）** 两仓推送返回 `401 Bad credentials`，
  连**只读** `GET /git/ref/heads/main` 也是 401，确认是凭据失效而非并发/超时；
  本地提交 `b6a49b0` 已完成、DIRTY 0、1337 tracked，但**远端 HEAD 仍停在
  105 的 `6f25da4` / 公仓 `d649f66`**，本轮远端 `ALL_MATCH` 无法复验。
  不重试绕过、不伪造推送结果、不改验收强度；需要新凭据后再推。

### 12.7 四值（106）

| 类 | 值 |
| --- | --- |
| 已证实 | 普通默认全授权、10 项高险硬性弹窗不可跳过、4 类 forbidden 含 credential 永拒、三组部署可切且未钉死、PKCE S256 向量自测 + URL 不含 verifier + state 校验、104 锁串联、出口仍默认 deny_all、真模型保持 pending、零新增 crate、CLI 三组实跑 |
| 已失败 | E429–E434 全留痕；E430 偶发并发 FAILED 未修（历史既有） |
| 未证实 | WFP 在 Win7/10/11 实机拦截、named pipe/UDS 真实通道、宿主弹窗 UI、CLI 跨调用确认态持久化 |
| 未启动 | 拉系统浏览器、绑 loopback、token exchange、真模型、真实进程/防火墙/转发、同意 UI |

### 12.8 未发通过标记

存在已失败 / 未证实 / 未启动项，按 `00:245` 不发通过标记、不附两个哈希。
`api::v1` 四行 `pub use`、LICENSE(35149B)、Cargo.toml、vendor、演示页、
102/103/104 行为、所有 `kcu` 命名全部零改动。
