# EnderLink Bridge

**陶瓦联机形状的接口 + EnderLink 式（EOS P2P）连接内核**，用 Rust 写成一个可内置进 Minecraft 启动器的常驻进程。

给启动器看的是「陶瓦联机」那套调用方式（`程序 --hmcl <file>` + 本地 HTTP API + 状态机），
启动器里已经写好的陶瓦集成代码**不用改**；但底层跑的不是 EasyTier，而是 EnderLink 的连接方式：
EOS 匿名设备登录 → 房间号 Lobby（`SHA-256(房间号)` 为唯一可搜索属性）→ P2P 打洞 / 中继隧道 →
把房间伪装成「局域网世界」出现在游戏多人列表。

```
┌──────────────────────── 启动器（无需改动）────────────────────────┐
│  Command: terracotta --hmcl <file>   →  等 {"port":N}             │
│  GET /state /state/scanning /state/guesting /state/ide /panic     │
└───────────────────────────┬───────────────────────────────────────┘
                            │ 本地回环 HTTP（陶瓦兼容契约）
┌───────────────────────────▼───────────────────────────────────────┐
│                     EnderLink Bridge（本程序）                     │
│  ┌─────────────┐  ┌──────────────┐  ┌─────────────────────────┐  │
│  │ 状态机      │  │ TCP 双向代理 │  │ UDP 4445 组播扫描 / 公告 │  │
│  │ /state JSON │  │ (每条连接一条隧道)│  │ 让 MC 看到「局域网世界」│  │
│  └──────┬──────┘  └──────┬───────┘  └────────────┬────────────┘  │
│         └─────────────────┼──────────────────────┘               │
│                   ┌───────▼────────┐                             │
│                   │  Transport trait │ ← 可插拔                   │
│                   └───┬─────────┬───┘                             │
│           MockTransport   EosTransport（--features eos，真实 SDK 已接入）│
└───────────────────────┼────────────────────────────────────────────┘
                        │ EOS Lobby + P2P 隧道（EnderLink 连接方式）
                   好友的 Bridge / 游戏客户端
```

---

## 现在的状态（重要，2026-12-05 三次更新）

**真实 EOS 后端已经接通并验证**：五项凭据 5/5、客户端策略已改为 Peer2Peer、
EOS C SDK v1.20.1.2 通过 `eos-sys` 预生成 FFI 绑定接入。
`cargo build --release --features eos` 可编译；`--eos-selftest` 会真实初始化 SDK
并完成匿名设备登录，输出 SDK 版本与 ProductUserId（实测退出码 0）。

| 项目 | 状态 | 说明 |
|---|---|---|
| 五项凭据 | ✅ 5/5 | 从后台导出文本导入，密钥不打印、不进交付包 |
| 客户端策略 | ✅ 已改 Peer2Peer | 匿名设备登录实测通过 |
| EOS C SDK | ✅ v1.20.1.2 | 从官方链接下载，不进工程 / 不进交付包；编译时用 `EOS_SDK_DIR` 指向 |
| `EosRuntime` | ✅ 已实现 | `eos_sys` FFI：初始化 / 匿名登录 / Lobby / P2P 收发 / 优雅退出 |

关键实现约束：**所有 EOS 调用（含初始化）都在单一 pump 线程**，退出前在同一线程
`EOS_Platform_Release` + `EOS_Shutdown`；否则进程退出会 SIGSEGV（已实测复现并修复）。

- 默认编译仍使用 **`MockTransport`**：进程内 Lobby + 本机环回 TCP 隧道，
  **开房 / 加入 / 状态流转 / 握手校验 / 数据转发 / 局域网公告全部真实可跑**，
  可直接用来联调启动器和跑自动化测试（同机两个进程也能互通）。
- 真实 EOS 后端：`cargo build --release --features eos`，把
  `libEOSSDK-Linux-Shipping.so` 放到可执行文件旁（Linux rpath `$ORIGIN`），
  用 `--eos-selftest` 验证凭据与策略。
- 凭据自检与后台文本导入已内置：`--check-config` 随时查看状态，
  `--import-credentials <后台导出.txt>` 支持产品设置页面表格与 SDK `SampleConstants.h` 片段
  （显式键值优先，只填空、不覆盖已有值、密钥不打印）。
- 状态机 / HTTP API / 代理 / 局域网层在切换后端时**零改动**。

> 注意：目前完成的是**单端匿名登录自检**，尚未做两台不同网络电脑的端到端打洞 /
> 中继验收。双机验收前请先用 `--eos-selftest` 确认单端登录正常。

---

## 快速开始

```bash
cd enderlink-bridge
cargo test                       # 28 项测试，含端到端隧道转发
cargo build --release

# 凭据自检（当前 5/5，并显示 EOS 后端状态）
./target/release/enderlink-bridge --check-config

# 从 Epic 后台复制的页面文本 / SDK 凭据片段导入
./target/release/enderlink-bridge --import-credentials kcu1.txt

# 普通模式：打印本地地址，浏览器打开 / 看控制台
./target/release/enderlink-bridge

# 调试：跳过 UDP 扫描，手动指定本机 MC 局域网端口
./target/release/enderlink-bridge --mc-port 25565

# 生成空白凭据配置模板
./target/release/enderlink-bridge --init-config
```

> 交付包 `enderlink-bridge.zip` 内含两个 Linux x86_64 二进制：
> `bin/enderlink-bridge-linux-x86_64`（Mock 后端，开箱即用、无需 SDK）与
> `bin/enderlink-bridge-linux-x86_64-eos`（真实 EOS 后端，运行时需把
> `libEOSSDK-Linux-Shipping.so` 放到二进制同目录，并自备凭据）。
> SDK 压缩包与 `eos.properties` 均不在交付包内。

手动试一遍（另开一个终端）：

```bash
curl 'http://127.0.0.1:<端口>/meta'
curl 'http://127.0.0.1:<端口>/state'                       # waiting
curl 'http://127.0.0.1:<端口>/state/scanning?player=Steve' # 开房
curl 'http://127.0.0.1:<端口>/state'                       # host-ok，拿到 room
# 另一个实例（同机 Lobby 文件互通）：
curl 'http://127.0.0.1:<另一端口>/state/guesting?room=<房间号>&player=Alex'
curl 'http://127.0.0.1:<另一端口>/state'                   # guest-ok，拿到 url
curl 'http://127.0.0.1:<端口>/state/ide'                   # 返回待机
curl 'http://127.0.0.1:<端口>/panic?peaceful=true'         # 退出
```

Rust 启动器的完整示例见 [`examples/launcher.rs`](examples/launcher.rs)：

```bash
BRIDGE_BIN=./target/release/enderlink-bridge cargo run --example launcher
```

---

## 启动器怎么接（零改动）

与集成陶瓦联机完全一致：

1. 把本程序二进制放到启动器目录。想让现有代码一个字都不改，可以直接把产物命名成
   `terracotta` / `terracotta.exe`（HMCL 等启动器按自己配置的路径拉起，重点是支持 `--hmcl`）。
2. 以 `terracotta --hmcl <临时文件>` 启动；HTTP 服务就绪后程序把 `{"port": <端口>}` 写入该文件
   （先写 `<file>.tmp` 再原子改名，与陶瓦一致）。Windows 下 `--hmcl` 会 fork 出 `--hmcl2` 工作进程，
   主进程等端口文件出现后退出，也和陶瓦一致。
3. 后台轮询 `GET /state`：UI 活跃约 500ms、后台约 15s；记录已见过的最大 `index`，忽略未增大的响应。
4. 开房 `GET /state/scanning?player=<名字>`，加入 `GET /state/guesting?room=<房间号>&player=<名字>`，
   返回主页 `GET /state/ide`，退出 `GET /panic?peaceful=true`。
5. 已有实例在跑时，新进程读 `terracotta.lock`（2 字节大端端口）复用端口，不会重复起服务。

Rust 启动器也可以直接把本 crate 当库用：`Controller` + `http::route` 内嵌，
或用 `http::client_get(port, "/state")` 访问子进程。

---

## HTTP API 对照（与陶瓦同形）

| 端点 | 行为 | 与陶瓦的差异 |
|---|---|---|
| `GET /meta` | 版本 / 平台 / `backend` | 新增 `backend`；`easytier_version` 标明实际后端 |
| `GET /state` | 状态机 JSON | 状态名、字段、`index`、`profile_index`、`profiles`、`difficulty` 全部一致；异常 `type` 0–5 一致，扩展 **6 = 被房主拒绝** |
| `GET /state/scanning` | 房主开房 | 支持 `room`（8 位码）、`player`、`public_nodes`（接受但本后端忽略）、扩展 `password` |
| `GET /state/guesting` | 加入房间 | `room` 用 8 位码；非法 / 非 waiting 返回 400；扩展 `password` |
| `GET /state/ide` | 返回待机 | 一致 |
| `GET /log?fetch=true` | 日志文本 | 一致 |
| `GET /panic?peaceful=true` | 优雅退出 | 一致 |
| `GET /` | 控制页 | 简易版 |
| `GET /room/code`、`/room/password`、`/room/lock`、`/room/ban`、`/room/unban` | 房间管理 | **扩展**（陶瓦没有，对应 EnderLink 的密码 / 锁定 / 踢出封禁） |

状态流转：`waiting → host-scanning → host-starting → host-ok` /
`waiting → guest-connecting → guest-starting → guest-ok` / `exception → (ide) → waiting`。
成员列表 `profiles[0]` 恒为房主或本机玩家，`kind` 为 `HOST` / `LOCAL` / `GUEST`。

---

## 与两个上游项目的差异

| 维度 | EnderLink（第 1 个链接） | 陶瓦联机（第 2 个链接） | 本程序 |
|---|---|---|---|
| 语言 | Java 8 + C++ 原生层 | Rust | **Rust** |
| 连接方式 | EOS 匿名登录 + Lobby + P2P 隧道 | EasyTier 组网 + Scaffolding 协议 | **EOS 那一套**（可插拔后端） |
| 对游戏的介入 | `-javaagent` hook Netty | 不注入游戏，本地端口转发 + 组播公告 | **不注入游戏**（组播公告，任意 MC 版本通用） |
| 房间码 | 8 位（去掉 `0/O/1/I/L`） | `U/XXXX-XXXX-XXXX-XXXX` | **8 位**（HTTP 里 `room` 只是字符串，启动器无感） |
| 房间管理 | 密码 / 锁定 / 换号 / 踢出 / 封禁 | 无 | 密码 / 锁定 / 封禁（换号可用 `room` 重新开房） |
| 启动器接口 | 无（JVM 参数 + 游戏内 Shift+F3 面板） | `--hmcl` + HTTP API + 状态机 | **陶瓦同形 HTTP API** |
| 许可 | MIT | AGPL-3.0 + 集成例外 | MIT |

### 链接与依赖替换对照

启动器里原本指向 EnderLink 的地方，现在改成：

| 原来 | 现在 |
|---|---|
| 下载 `enderlink.jar` / `enderlink-setup.exe` | 内置本程序二进制（无需下载任何 jar） |
| `-javaagent:enderlink.jar` JVM 参数 | 不再需要；启动器拉起 `terracotta --hmcl <file>` |
| `eos.properties` 打进 jar | 运行时注入：`eos.properties` 或 `EOS_*` 环境变量 |
| 游戏内 Shift+F3 面板 | 启动器自己的 UI + `GET /state` |
| `https://github.com/Ayndpa/EnderLink` | 接口契约参考 `https://burningtnt.github.io/Terracotta/http-api/`；实现在本仓库 |

---

## 目录结构

```
src/
  main.rs            入口：--hmcl / --hmcl2、锁文件、端口回写、Windows 引导
  controller.rs      状态机（对齐 /state）、开房/加入后台流程、成员管理
  http.rs            127.0.0.1 随机端口 HTTP 服务 + 路由 + 内置 GET 客户端
  room.rs            8 位房间码、SHA-256 Lobby 键、密码/锁定/封禁
  handshake.rs       隧道握手（房间号/玩家名/密码/UUID/版本校验与拒绝原因）
  transport/
    mod.rs           Transport / HostHandle / Duplex trait、后端选择
    mock.rs          进程内 Lobby + 环回 P2P 隧道（当前默认）
    eos.rs           真实 EOS 后端（eos_sys FFI，单 pump 线程，--features eos）
  proxy.rs           TCP 双向代理、每条连接一条隧道、加入端本地监听
  lan.rs             UDP 4445 组播扫描 / 伪造局域网世界公告
  lock.rs            terracotta.lock 兼容锁
  meta.rs  logging.rs
  config.rs          凭据加载、自检、后台表格 / SDK 片段解析与导入
docs/EOS_INTEGRATION.md   EOS 接入清单与自检说明
examples/launcher.rs      启动器集成示例
tests/                    端到端 + HTTP 契约测试
eos.properties            真实凭据（5/5，0600、已忽略、已从交付包剔除）
eos.properties.example    空白凭据模板
```

---

## 测试 / 构建

```bash
cargo test                                                 # 28 项：23 单测 + 4 集成 + 1 文档测试
cargo check --features eos --all-targets                    # 验证 EOS 分支也能编译
cargo build --release                                      # Mock 后端（默认可用）
EOS_SDK_DIR=/path/to/SDK cargo build --release --features eos  # 真实 EOS 后端
cp /path/to/SDK/Bin/libEOSSDK-Linux-Shipping.so target/release/  # 动态库放到二进制旁
./target/release/enderlink-bridge --eos-selftest            # 真实 SDK 初始化 + 匿名登录
```

覆盖到的关键链路：房间码生成/容错解析、Lobby 哈希、隧道握手与全部拒绝原因、
帧编解码、状态机 `index` 语义、HTTP 契约与真实 TCP 往返、
**开房 → 加入 → 游戏连接经隧道转发到房主 MC 端口并回声**、密码错误进入 `exception`。

---

## 许可与合规

- 本仓库代码为独立实现，采用 **MIT**。
- 连接方式（房间号 + EOS Lobby/P2P 隧道 + 局域网世界呈现）参考
  [EnderLink](https://github.com/Ayndpa/EnderLink)（MIT）的公开实现说明。
- 接口契约（HTTP API / 状态机 / 锁文件）参考
  [陶瓦联机文档](https://burningtnt.github.io/Terracotta/http-api/)；**没有复制、链接或打包陶瓦的代码与二进制**。
  陶瓦是 AGPL-3.0 + 集成例外，本项目只仿其接口形状，属于独立实现。
- 若你的启动器同时保留了官方陶瓦集成，按陶瓦要求打包其未修改二进制时，
  需在界面明显处标注陶瓦联机版权信息。

---

## 已知局限 / 下一步

1. **Mock 不跨机器、不评估 NAT**：真实 EOS 后端接入后由 SDK 处理打洞 / 中继与 `difficulty`。
2. `guest-ok.profiles` 目前只上报本机玩家；房主端有完整成员列表。
   需要加入端也显示全员时，可加一条控制隧道周期性同步（不影响现有契约）。
3. 房主端「MC 服务器失联自动关房」（陶瓦异常 `type=4`）目前只做了隧道级检测，
   接入 EOS 后建议补一个 5 秒一次的 `0xFE` 探测。
4. `public_nodes` 参数被接受但忽略（EOS 用 Epic 中继，不需要 EasyTier 公共节点）。
5. **下一步**：用两台不同网络的电脑做端到端打洞 / 中继验收。
   先用 `--eos-selftest` 确认单端登录正常，再以 `A --hmcl a.port`、
   `B --hmcl b.port` 双进程验证开房 / 加入。随时用 `--check-config` 核对进度。
