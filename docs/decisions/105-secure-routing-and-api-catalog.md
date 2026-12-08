# 105 登记：CLI 确认闸门 / 禁止自管理 / 核心保护层 / 内部路由 API 层 / 271 条 API

## 1. 用户本轮指令（逐字要点）

「cli可能我打算限制,删除需要用户确认（用户可以一键授权所有确认），
禁止插件自己管理自己，禁止插件动用启动器的核心保护层（
token文件禁止被直接读取,可以通过抽象性的调用,但是方式不能离开本机,
也不可以交给外部的其他工具），可以被日志监视。另外我打算引入一条机制，
就是说内部路由api层，这一层是在经过我认证以后呢的那些安全插件可以
直接读取这一层，其他的插件只能运行在外层，然后其他的api你去想，
根据咱们启动器的功能，起码你都得想出来200以上」

拆成 5 条硬约束 + 1 条数量要求：

- **S1** 删除 / 破坏性操作需用户确认；支持一键授权所有确认。
- **S2** 禁止插件自己管理自己（含别名、委托代理绕过）。
- **S3** 核心保护层：token / 保护文件禁止直接读取；只允许抽象调用；
  方式不能离开本机、不能交给外部工具；可被日志监视。
- **S4** 内部路由 API 层：经 owner 认证的安全插件可直接读这一层；
  其余插件默认只在外层。
- **S5** 尽量开放（沿用 101 口径），除安全必要项外不收口。
- **S6** 按启动器功能想出 **>=200** 条 API。

按 102 起的澄清：消息里的链接、解析失败提示、工具调用停止提示等均为
平台随消息携带的历史/系统内容，非用户发送、非需求输入；本轮未据此推断意图。

## 2. 先查再定（按 103 的方法论）

| 参考 | 查到的做法 | 105 对应点 |
| --- | --- | --- |
| OpenSSH agent restriction | 私钥永不出 agent，客户端只送待签数据，agent 返回签名；可加 destination binding 与确认 | `credential_use` 只返回 `result=performed` + `token:null`；本机 transport 白名单 |
| WASI capability security | 默认无 ambient authority，宿主按 import 显式授予，deny-by-default | Outer 默认全部外层；Inner 需 owner 显式 certify |
| VS Code workspace trust | `capabilities.untrustedWorkspaces` 的 `true / limited / false` 三档，静态声明 | Outer / Inner / Core 三档 + `certified` 标记 |
| OAuth 2.0 scope / consent | 同意屏列出 scope，用户可一次授予多个范围，scope 越窄越好 | `confirm_one` 单条 + `approve_all` 一键授权所有确认；`revoke_all` 可撤销 |
| Android `protectionLevel=signature` | 同证书签名才自动授予，不需要用户确认 | owner 认证等价一次用户动作，插件不能自认证 |
| macOS XPC privileged helper | root helper 接口「小而硬」，调用方只能选白名单工具，永远选不了「跑什么命令」；无 shell、有超时 | 凭据调用只能选 `scope`+`operation`，不能给路径 / 命令 / URL；transport 枚举固定 |
| OWASP Logging Cheat Sheet / NIST AU-3, AU-9 | 记录 actor / object / action / time / outcome，**排除访问令牌、密码、会话标识**；日志本身也是保护对象 | 审计行只有 code / opaque target / transport / revision；full view 仅 owner + certified |
| Chrome `identity` API | 扩展拿 OAuth token 的抽象入口，granular permissions 逐项同意 | `confirm_one` 逐项 + `approve_all` 批量；不返回 token 原文 |

## 3. 落地：`src/plugins/api_catalog.rs` —— 271 条 API

**28 个功能域，271 条 API**（超过 200），按 094/096 的功能归类与
100/101/102/103/104 已实现模块铺开，不是凑数重复：

```
launcher 12 · instance 12 · version 10 · auth 11 · download 12 · mod 12 ·
plugin 13 · security 12 · route 10 · settings 10 · appearance 9 · i18n 8 ·
window 9 · ui 9 · java 8 · server 10 · world 10 · skin 9 · projection 9 ·
backup 8 · notice 8 · diagnostics 9 · model 8 · network 10 · installer 9 ·
cli 8 · storage 8 · lifecycle 8
```

三层：`outer 245`（默认全开放）/ `inner 18`（owner 认证插件可读）/
`core 8`（仅抽象调用）。标记统计：`destructive 29`（全部带 confirm）、
`selfdeny 13`、`direct_read_denied 3`、`owner_only 11`、`certified_only 18+`。

每条是 `(id, domain, tier, flags)` 四元组，`validate_apis()` 在启动时
做 fail-closed 自检：条目数、id 唯一、域前缀一致、每域 >=8、三层齐备、
core 必须 protected+localonly+audit、inner 必须 certified、destructive
必须 confirm、certify 必须 owner。

公仓 `kculauncherpc/secure-api-catalog.md` 逐条列出全部 271 条及标记。

## 4. 单一路由闸门 `api_catalog::route(...)`

决策顺序（硬禁在前，确认在后）：

1. `deny_all` → `denied_deny_all`（如 `plugin.self.manage`）
2. `direct_read_denied` → `denied_core_protected_direct_read`（token 文件永远读不到）
3. `selfdeny` 且 `target == actor` / 别名解析后 == actor / 委托链尾 == actor
   → `denied_self_management`
4. `core` 且非 `abstract` → 同样拒绝
5. `localonly` 且 transport 非本机 → `denied_remote_transport`
6. `owner` 且非 owner → `denied_owner_only`
7. `inner`/`certified` 且外层插件 → `denied_uncertified`
8. `destructive`/`confirm` 且未确认 → `needs_confirmation`
9. 其余 → `allowed`

`Transport` 只允许 `in_process` / `own_local_broker`；
`remote / external_tool / subprocess / url` 一律拒绝。这就落实
「方式不能离开本机，也不可以交给外部的其他工具」。

## 5. `src/plugins/inner_route.rs` —— 状态机

- **S1 确认**：`confirm_one(owner, api, target)` 逐项；
  `approve_all(owner)` 一键授权所有确认（会话级，`revoke_all` 可撤）；
  `confirm_all` 或 `confirmed_ops` 命中才放行删除。**插件不能自己确认**
  （`plugin_cannot_confirm`），这是「用户确认」的关键，不是插件弹窗。
  `delete()` 只改内存集合演示，不碰真实文件。
- **S2 自管理**：所有 plugin 生命周期 / 授权 / 黑名单 / 别名条目带
  `selfdeny`；别名与委托链尾一起比对，防「让别的插件代管自己」。
- **S3 核心保护层**：`auth.read_token_file`、`storage.protected.read`、
  `security.protected.read_raw` 三条 `direct_read_denied` 永拒；
  `auth.use_credential` / `security.credential.sign` 等 5 条 `abstract`
  只返回 `{result: performed, token: null, transport, audit_seq}`；
  不读文件、不建 socket、不起子进程、不调外部工具（`std::fs` /
  `TcpStream` / `Command::new` / `reqwest` / `env::var` 全被守卫扫）。
  每次调用写一行 `[KCU] secure actor=... api=... decision=... target=<opaque> ...`，
  target 用 `identity_hash` 转不透明摘要；`audit_view` 只对 owner +
  certified inner 开放，外层只拿计数（OWASP/NIST 的日志保护口径）。
- **S4 内部路由层**：`certify(owner, plugin)` 后该插件从 `OuterPlugin`
  升 `CertifiedInner`，可读 `route.table.read` / `security.audit.read` /
  `world.seed.read` / `model.provider.bind` 等内层；未认证一律
  `denied_uncertified`。**默认所有插件都在外层**，认证只能由 owner 做，
  插件不能自认证、不能给别的插件认证。
- **S5 开放**：245 条 outer API 无额外门槛；101 的 `core.locked.*` /
  `core.secure.*` 仍只保留查询能力，不新增白名单收口。

## 6. CLI（102 的 20 条 + 103 的 3 条 + 104 的 1 组一条没删）

```
kcu_pluginctl secure status | fields | catalog
kcu_pluginctl secure catalog-domain <d> | catalog-tier <outer|inner|core>
kcu_pluginctl secure route <owner|plugin:id> <api> [target] [transport]
kcu_pluginctl secure certify <actor> <plugin> | revoke-cert <actor> <plugin>
kcu_pluginctl secure confirm <actor> <api> [target]
kcu_pluginctl secure approve-all <actor> | revoke-all <actor>
kcu_pluginctl secure delete <actor> <target>
kcu_pluginctl secure credential <actor> <scope> <op> [transport]
kcu_pluginctl secure audit <actor> | watch <actor> | selftest
```

`src/bin/kcu_pluginctl.rs` 现在持有一个 `SecureRuntime` 并在同一进程内
分流 `secure` 命令，所以 `approve-all` 之后连续 `delete` 真的会放行，
不是每次命令重建空状态。`secure selftest` 用隔离实例一次跑完
「无确认删除被拒 → 插件自确认被拒 → 自管理被拒 → 未认证内层被拒 →
token 直读被拒 → 远端 transport 被拒 → owner 认证后内层开放 →
approve-all 后两个删除全过 → 凭据调用 token 为 null」全链路。

## 7. 没改的东西（按「不破坏原仓功能」）

`api::v1` 四行 `pub use`、101 注册表、102 九个模块行为、
103 草案、104 登录锁模块本体、原 `lightweight/login.rs`、
LICENSE、Cargo.toml / Cargo.lock、vendor、演示页、语言包全未动；
**零新增 crate**。102 的 `unload` / `blacklist remove` 等既有命令行为
保持原样，真接线到 105 闸门列为 Q-105-02 待拍板，不擅自改测试。

## 8. 验证

- lib 单测 **984/0**（104 为 958，105 新增 26 个）
- 全量 `cargo test` / `cargo build` / Win GNU 待最终执行
- 守卫 **47/0**（新增第 47 个 `secure_api_guard`）
- CI 三静扫 / panic_guard / 104 命名基线 待最终汇总
- 两仓推送与逐文件 `ALL_MATCH` 待最终执行

## 9. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 271 API / 28 域 / 三层；删除需确认 + 一键授权 + 可撤销；别名/委托自管理拒绝；token 直读永拒；抽象调用本机且 token:null；审计可监视且不含密；内层需 owner 认证；零新增 crate |
| 已失败 | 无功能返工；编译期修 6 处（域名统一 `route`、3 处断言口径、2 处 unused），全留痕未降验收 |
| 未证实 | 真实 token 文件路径与宿主加载钩子、真实 UI 删除确认弹窗、MSVC/Win7、认证插件的真实签名链 |
| 未启动 | 102 既有 CLI 破坏性命令接线到闸门、真实凭据后端、插件清单 `capabilities` 接线、签名轮换/撤销、跨进程会话持久化 |

## 10. 待拍板（按授权直接写在结果里，不阻塞）

- **Q-105-01** 271 条是否够？要按域继续扩到 300 / 按 096 的 348 条行为链
  一一对齐？当前按 28 域铺满，没有重复凑数。
- **Q-105-02** 102 既有 `unload` / `blacklist remove` 等破坏性命令是否现在
  全部改走确认闸门？改了会动 102 单测，按「不破坏守卫」暂未动。
- **Q-105-03** `approve-all` 是会话级（当前，进程内）还是要跨进程持久化？
  持久化需要落盘，会引入 IO，当前未做。
- **Q-105-04** owner 认证的凭据形态：复用 104 的编译期锚点 / 独立密钥 /
  设备本地确认？当前由 owner Actor 表示，未接真实签名。
- **Q-105-05** core 抽象调用的真实后端（本地 agent / DPAPI / Keychain /
  进程内凭据槽）何时接？当前只返回 performed code。
- 102/103/104 遗留项继续等：真模型、Extism/abi_stable、GPL 边界、
  entry native/wasm、登录页真实载体与占位锚点真值。
