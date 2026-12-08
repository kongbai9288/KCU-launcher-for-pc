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
