# EOS 接入清单

更新时间：2026-12-05（三次更新）。**凭据 5/5、策略已改 Peer2Peer、SDK 已接入并实测登录成功**。

真实 EOS 后端已经接通：`EosRuntime` 全部方法由 `eos-sys` 预生成 FFI 实现，
所有 EOS 调用（含初始化）固定在单一 pump 线程，退出前在同一线程释放平台并 `EOS_Shutdown`。
`cargo build --release --features eos` 可编译，`--eos-selftest` 实测匿名登录成功、退出码 0
（SDK 版本 `1.20.1.2-61032899@Public`）。

仍待完成的只有**双机端到端验收**：两台不同网络电脑验证打洞 / 中继。

随时运行下面这条命令查看最新状态（密钥不会打印）：

```bash
./target/release/enderlink-bridge --check-config
```

---

## 0. 当前凭据状态

| 字段 | 环境变量 | 状态 | 值 |
|---|---|---|---|
| Product ID | `EOS_PRODUCT_ID` | ✅ | `<redacted-id>` |
| Sandbox ID | `EOS_SANDBOX_ID` | ✅ | `<redacted-id>`（**Live**） |
| Deployment ID | `EOS_DEPLOYMENT_ID` | ✅ | `<redacted-id>`（**Live Deployment**） |
| Client ID | `EOS_CLIENT_ID` | ✅ | `<redacted-client-id>` |
| Client Secret | `EOS_CLIENT_SECRET` | ✅ | 已设置，不显示 |

完整值在工程根目录的 `eos.properties`：`0600` 权限、被 `.gitignore` 忽略、
**已从 `enderlink-bridge.zip` 交付包中剔除**。请勿把它提交到公开仓库或打进公开分发包。

凭据来自两次后台导出：

```bash
# 第一次：产品设置页面（只有 3 个 ID，客户端尚未创建）
./target/release/enderlink-bridge --import-credentials kcu.txt

# 第二次：客户端创建完成，含 SDK 的 SampleConstants.h 片段（补齐 Client ID / Secret）
./target/release/enderlink-bridge --import-credentials kcu1.txt
```

导入器支持产品设置页面表格（中文表头 + 32 位十六进制 ID）和
`static constexpr char ClientCredentialsId[] = "...";` 形式的 SDK 凭据片段；
**显式键值优先于 32 位 ID 的启发式推断**，且只填空、不覆盖已有值。

> Live 沙盒 / Live 部署这一点很关键：Dev / Stage 沙盒只允许「玩家组」账号登录，
> 匿名设备登录会被拒（`deployment_user_access_forbidden`）。EnderLink 的开发文档也明确写了。

---

## 0.1 ✅ 客户端策略：已改为 Peer2Peer

用户已按提示把 `kcu launcher` 关联的策略从 `kcu plus自定义` 改为 `kcu p2p`（Peer2Peer）。
`--eos-selftest` 的匿名设备登录（`EOS_ECT_DEVICEID_ACCESS_TOKEN`）实测成功，证明策略配置正确。

| 策略 | 功能列表 | 能否用于本程序 |
|---|---|---|
| `kcu p2p`（**Peer2Peer**） | Achievements, Leaderboards, **Lobbies**, Metrics, Notifications, Player Data Storage, Player Reports, Progression Snapshot, Sanctions, Sessions, Stats, Title Storage, Voice | ✅ 当前使用 |
| `kcu plus自定义` | **Lobbies**, Notifications, Sanctions, Sessions, Stats, Title Storage | ❌ 缺少 Connect 匿名登录能力 |

> Epic 官方把 **P2P / Peer2Peer** 预定义策略定义为「想要启用端对端托管多人比赛的
> 不可信客户端软件」，正是本程序（房主即主机）的场景 [^2]；Lyra 教程也要求
> listen server 类产品选 Peer2Peer [^3]。

---

## 1. 自检

```bash
./target/release/enderlink-bridge --check-config
```

输出包含：五项凭据是否齐全（ID 脱敏、密钥不显示）、配置文件路径、EOS C SDK 是否就位、
当前编译后端（`mock` / `eos`），以及缺项或「SDK 未接线」时的下一步操作。
启动器也可以在启动时静默跑一次，把结论打进自己的日志。

---

## 2. EOS C SDK（✅ 已从官方链接获取并接入）

SDK 由用户提供的官方下载链接获取（`archive_id=948`），版本 **v1.20.1.2**，
大小约 527 MB。**SDK 压缩包不进工程、不进交付包**（用户受 20MB 附件限制无法上传，
由沙箱直接下载）。

FFI 定义使用 [`eos-sys`](https://crates.io/crates/eos-sys) v0.1.1 的预生成绑定，
已与真实 SDK 的 `*_API_LATEST` 常量逐一核对（`EOS_PLATFORM_OPTIONS_API_LATEST 15`、
`EOS_CONNECT_LOGIN_API_LATEST 2`、`EOS_P2P_MAX_PACKET_SIZE 1170` 等）。
`eos-sys` 遗漏了 `EOS_GetVersion`，在 `eos.rs` 里手动补了一条 extern 声明。

构建时通过环境变量指向本机 SDK：

```bash
export EOS_SDK_DIR=/path/to/EOS-SDK   # 其 Bin/ 下需有对应平台的动态库
cargo build --release --features eos
```

`build.rs` 会按平台链接 `EOSSDK-Win64-Shipping` / `libEOSSDK-Linux-Shipping` /
`EOSSDK-Mac-Shipping`，Linux 设 `$ORIGIN` rpath、macOS 设 `@loader_path`。
运行时把对应平台的 `EOSSDK-*-Shipping` 动态库放到可执行文件旁边即可。

---

## 3. `EosRuntime` 的 6 个方法（✅ 已用 `eos_sys` FFI 实现）

所有 SDK 调用都收敛在 `src/transport/eos.rs`，方法体已全部填实，不再是骨架：

| 方法 | 实际调用的 EOS API | 备注 |
|---|---|---|
| `initialize` | `EOS_Initialize` → `EOS_Platform_Create` | 在 pump 线程内执行；5 项凭据填入 platform options |
| `anonymous_login` | `EOS_Connect_CreateDeviceId` → `EOS_Connect_Login`（`EOS_ECT_DEVICEID_ACCESS_TOKEN`） | 返回 ProductUserId；失败按 5/10/20 秒退避重试 |
| `create_lobby` | `EOS_Lobbies_CreateLobby` | 属性**只放** `mch=SHA-256(房间号)`、`ver`、`pw` |
| `find_lobby` | `EOS_Lobbies_Search` → 取房主 ProductUserId | Lobby key 用房间号哈希，明文不进 Lobby |
| `send_packet` | `EOS_P2P_SendPacket` | 单包 ≤ **1170 字节**；`EOS_PR_ReliableOrdered` |
| `register_tunnel` | pump 收包按 channel 分发到 `Incoming::push` | 连接关闭时 `Incoming::close()` |

配套实现：

- `EosHost::accept` / `close`：从 pump 线程维护的待接受隧道队列取新连接，
  分配 channel（正向 1..127，反向 +0x80），包装成 `EosTunnel`；关闭时销毁 Lobby。
- `selftest()`：只做初始化 + 匿名登录，供 `--eos-selftest` 使用。
- `shutdown_runtime()`：通知 pump 线程退出并 join，线程内完成
  `EOS_Platform_Release` + `EOS_Shutdown`。

5 项凭据在 `init_platform()` 里填入（顺序与 EnderLink 的 `login.cpp` 一致）：

```text
ProductName      = "enderlink-bridge"（仅本地显示）
ProductId        = config.product_id
SandboxId        = config.sandbox_id       // Live
DeploymentId     = config.deployment_id    // Live Deployment
ClientId         = config.client_id
ClientSecret     = config.client_secret
```

---

## 4. 线程与分包约束（✅ 已实现，含一次实测修复）

- **EOS SDK 不是线程安全的**：所有 EOS 调用都在单一 **pump 线程**上执行，
  **包括 `EOS_Initialize` / `EOS_Platform_Create`**。其他线程只通过命令队列 /
  出站队列 / Slot 与 pump 线程通信，不直接调 SDK。
  > 实测教训：初版把初始化放主线程、`EOS_Platform_Tick` 放 pump 线程，
  > 结果 `Tick` 触发 SIGSEGV（gdb 定位到 `eos.rs:474`）。EOS SDK 依赖线程局部状态，
  > 初始化和 Tick 必须同线程。已改为在 pump 线程内初始化，主线程只等 Slot 信号。
- **退出必须优雅**：pump 线程收到 shutdown 信号后，在同一线程执行
  `EOS_Platform_Release` + `EOS_Shutdown` 再退出。否则进程退出时 SDK 后台线程
  仍在跑，会再次 SIGSEGV（初版自检输出成功后 exit 139，已修复为 exit 0）。
- 出站队列超过 **8 MB** 时阻塞，起背压作用，避免内存爆掉。
- 每条 TCP 连接占一条独立可靠有序 channel；`GuestEndpoint` 已经是
  「每条本地连接新建一条隧道」，与之天然对应。
- 房主关闭局域网世界 / 退出游戏时，销毁 Lobby 并关闭隧道。

---

## 5. 编译与切换

```bash
# 默认：Mock 后端，无需 SDK，可直接跑通全流程
cargo build --release

# 真实 EOS 后端：需指向本机 SDK
export EOS_SDK_DIR=/path/to/EOS-SDK
cargo build --release --features eos
cp "$EOS_SDK_DIR/Bin/libEOSSDK-Linux-Shipping.so" target/release/   # Linux
./target/release/enderlink-bridge --eos-selftest
```

启用 `--features eos` 后，**凭据缺失会直接报错退出**，不会悄悄降级成 Mock。
`/meta` 的 `backend` 字段会显示 `eos`，启动器可以据此判断当前后端。
Windows 把 `EOSSDK-Win64-Shipping.dll`、macOS 把 `libEOSSDK-Mac-Shipping.dylib`
放到可执行文件旁即可（rpath 已分别设为 `$ORIGIN` / `@loader_path`）。

---

## 6. 验收清单

已完成：

1. ✅ `cargo test --all-targets` 全绿（28 项，含端到端隧道转发、后台表格与 SDK 片段解析）。
2. ✅ `--check-config` 显示 5/5；客户端策略已改 Peer2Peer。
3. ✅ `cargo build --release --features eos` 通过，`EosRuntime` 6 个方法全部实现。
4. ✅ `--eos-selftest` 实测：SDK `1.20.1.2-61032899@Public`，匿名登录返回
   ProductUserId，退出码 0（凭据 / Live 沙盒 / 部署 / 策略均有效）。

待完成（需真实双机环境）：

5. ⬜ 同机两个进程：`A --hmcl a.port`、`B --hmcl b.port`，A 开房、B 用房间号加入，
   B 的 `/state` 出现 `guest-ok` 与 `url`。
6. ⬜ 两台不同网络环境的电脑：验证打洞直连与中继两种路径都能进服。
7. ⬜ 版本不一致 / 密码错误 / 房间锁定 / 设备封禁，分别落到 `exception` 的正确 `type`。
8. ⬜ 启动器界面明显处标注陶瓦联机版权信息（见 README 的许可章节）。

[^1]: 客户端与策略的创建顺序参考 [Epic 入门指南](https://dev.epicgames.com/docs/zh-Hans/epic-online-services/eos-get-started/get-started-guide/set-up-account-and-download-eos-sdk) 与 [EOS Integration Kit 配置文档](https://eik.betide.studio/getting-started/configuration)。

[^2]: [Epic 官方文档：客户端与客户端策略参考 — 预定义客户端策略类型](https://dev.epicgames.com/docs/epic-online-services/eos-fundamentals/client-and-client-policy/client-policy-reference?lang=zh-CN)。

[^3]: [Epic 官方文档：将 EOS 用于 Lyra — 选择 Peer2Peer 客户端策略类型](https://docs.unrealengine.com/5.1/zh-CN/using-lyra-with-epic-online-services-in-unreal-engine)。
