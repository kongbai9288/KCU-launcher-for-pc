# KCU Launcher for PC — REST API 设计规范

> **署名**: GLM  
> **版本**: v1.0.0  
> **基础项目**: [KCU-launcher-for-pc](https://github.com/kongbai9288/KCU-launcher-for-pc)  
> **许可**: GPL-3.0

---

## 1. 设计概述

KCU Launcher 的内核（`kcu-core` crate）已经实现了完整的插件 API 注册表、信封消息系统、
实例管理、下载管理、更新器等核心能力。本设计在内核之上增加一层 **HTTP REST API**，
将启动器能力对外暴露，用于：

- 前端 Web UI 与启动器通信
- 第三方工具集成
- 远程管理（受控于本地 Broker）
- 自动化脚本调用

### 1.1 架构定位

```
┌─────────────────────────────────────────────────┐
│  外部消费者                                       │
│  (Web UI / CLI / 第三方工具 / 自动化脚本)         │
└────────────────────┬────────────────────────────┘
                     │  HTTP REST (JSON)
┌────────────────────▼────────────────────────────┐
│  api_server 模块 (本设计)                        │
│  ├── Router      — 路由匹配 + 中间件链           │
│  ├── Auth        — Token 认证 + 权限校验          │
│  ├── Handlers    — 各域处理器                     │
│  └── Models      — 请求/响应数据模型              │
└────────────────────┬────────────────────────────┘
                     │  Envelope (内部消息)
┌────────────────────▼────────────────────────────┐
│  kcu-core 内核                                   │
│  ├── core/       — 40+ 核心模块                   │
│  ├── plugins/    — 插件 ABI + API 注册表          │
│  ├── dispatcher/ — 任务调度                       │
│  ├── updater/    — 更新策略 + 验证                │
│  └── lightweight/— 轻量下载/加载                  │
└─────────────────────────────────────────────────┘
```

### 1.2 设计原则

| 原则 | 说明 |
|------|------|
| **信封对齐** | 每个 HTTP 响应包裹在 `Envelope` 结构中，与内核 `Kind::Response` 一致 |
| **分层安全** | API 分 `outer` / `inner` / `core` 三层，与 `api_catalog.rs` 的 `ApiTier` 对齐 |
| **确认机制** | 破坏性操作返回 `409 Needs Confirmation`，携带 `confirm_token` |
| **凭证不出域** | 凭证操作仅限 `in_process` / `own_local_broker`，与 `Transport::local_only()` 一致 |
| **插件隔离** | 插件不能管理自身，与 `DeniedSelfManagement` 规则对齐 |
| **版本稳定** | 路径前缀 `/api/v1/`，破坏性变更升 v2 |

---

## 2. 通用约定

### 2.1 Base URL

```
http://127.0.0.1:{PORT}/api/v1
```

默认端口由 `core::config` 决定，启动时可通过 `--api-port` 覆盖。

### 2.2 信封响应格式

所有响应统一使用 `Envelope` 格式（对齐 `core::envelope::Envelope`）：

```json
{
  "request_id": "fb682a9c-378d-5faf-919a-502fb45585db",
  "kind": "Response",
  "target": "instance.list",
  "data": { ... },
  "error": null
}
```

| 字段 | 类型 | 说明 |
|------|------|------|
| `request_id` | string | RFC 9562 v5 UUID，由 `derive_id()` 生成 |
| `kind` | string | 固定 `"Response"` 或 `"Event"`（SSE 推送时） |
| `target` | string | API 目标标识，如 `instance.list` |
| `data` | object \| null | 业务数据 |
| `error` | string \| null | 错误信息，非 null 时 `data` 为 null |

### 2.3 认证

使用 Bearer Token 认证（对齐 `core::consent` 授权机制）：

```
Authorization: Bearer {token}
```

Token 通过启动器首次运行时的 `core::first_run` 流程生成，存储于 `core::storage` 加密区。
未认证请求返回 `401 Unauthorized`。

### 2.4 权限分层

| 层级 | ActorTier | 可访问 API 范围 |
|------|-----------|----------------|
| Outer | `outer_plugin` | 所有 `ApiTier::Outer` API |
| Inner | `certified_inner` | Outer + Inner |
| Owner | `owner` | 全部（含 Core） |

### 2.5 确认机制

破坏性操作（含 `destructive` flag 的 API）需要两步：

1. 发起请求 → 返回 `409 Conflict`，携带 `confirm_token`
2. 携带 `confirm_token` 重新请求 → 执行操作

```json
// Step 1: 409 Response
{
  "request_id": "...",
  "kind": "Response",
  "target": "instance.delete",
  "data": null,
  "error": "needs_confirmation",
  "confirm_token": "d4bf11e5-29b6-5b3f-a553-5701cc26efd5",
  "confirm_expires_in": 30
}
```

### 2.6 错误码

| HTTP | error 字段 | 说明 |
|------|-----------|------|
| 400 | `bad_request` | 请求参数错误 |
| 401 | `unauthorized` | 未认证 |
| 403 | `forbidden` | 权限不足 |
| 404 | `not_found` | 资源不存在 |
| 409 | `needs_confirmation` | 需要确认（破坏性操作） |
| 409 | `duplicate` | 资源已存在 |
| 413 | `payload_too_large` | 超过 64KB |
| 429 | `rate_limited` | 请求频率超限 |
| 500 | `internal_error` | 内部错误 |

---

## 3. API 端点目录

### 3.1 系统 (system)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| GET | `/system/info` | `system.info` | outer | 启动器版本、运行模式 |
| GET | `/system/health` | `system.health` | outer | 健康检查 |
| GET | `/system/stats` | `system.stats` | outer | 运行统计 |
| GET | `/system/diagnostics` | `system.diagnostics` | inner | 诊断信息 |
| POST | `/system/shutdown` | `system.shutdown` | owner | 关闭启动器 `confirm` |

### 3.2 实例管理 (instances)

| 方法 | 路径 | 目标 | 层级 | Flags | 说明 |
|------|------|------|------|-------|------|
| GET | `/instances` | `instance.list` | outer | | 列出所有实例 |
| POST | `/instances` | `instance.create` | outer | | 创建实例 |
| GET | `/instances/{id}` | `instance.read` | outer | | 实例详情 |
| PUT | `/instances/{id}` | `instance.update` | outer | | 更新实例配置 |
| DELETE | `/instances/{id}` | `instance.delete` | outer | `destructive,confirm` | 删除实例 |
| POST | `/instances/{id}/launch` | `instance.launch` | outer | | 启动实例 |
| POST | `/instances/{id}/stop` | `instance.stop` | outer | | 停止实例 |
| GET | `/instances/{id}/progress` | `instance.launch_progress` | outer | | 启动进度 |
| POST | `/instances/{id}/import` | `instance.import` | inner | | 导入实例 |
| POST | `/instances/{id}/rollback` | `instance.rollback` | inner | `confirm` | 回滚实例 |

### 3.3 插件管理 (plugins)

| 方法 | 路径 | 目标 | 层级 | Flags | 说明 |
|------|------|------|------|-------|------|
| GET | `/plugins` | `plugin.list` | outer | | 插件列表 |
| GET | `/plugins/catalog` | `plugin.catalog` | outer | | API 目录 |
| POST | `/plugins/load` | `plugin.load` | inner | | 加载插件 |
| POST | `/plugins/{id}/unload` | `plugin.unload` | inner | `selfdeny` | 卸载插件 |
| GET | `/plugins/{id}` | `plugin.read` | outer | | 插件详情 |
| GET | `/plugins/{id}/apis` | `plugin.apis` | outer | | 插件 API 列表 |
| POST | `/plugins/{id}/invoke` | `plugin.invoke` | outer | | 调用插件 API |
| POST | `/plugins/{id}/certify` | `plugin.certify` | owner | `certify` | 认证插件 |
| GET | `/plugins/route-table` | `plugin.route_table` | inner | | 路由表 |

### 3.4 下载管理 (downloads)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| GET | `/downloads` | `download.history` | outer | 下载历史 |
| POST | `/downloads` | `download.create` | outer | 创建下载任务 |
| GET | `/downloads/{id}` | `download.read` | outer | 下载详情 |
| DELETE | `/downloads/{id}` | `download.cancel` | outer | 取消下载 |
| GET | `/downloads/progress` | `download.progress` | outer | 下载进度 (SSE) |
| GET | `/downloads/sources` | `download.sources` | outer | 下载源列表 |
| POST | `/downloads/sources` | `download.sources.add` | inner | 添加下载源 |

### 3.5 模组管理 (mods)

| 方法 | 路径 | 目标 | 层级 | Flags | 说明 |
|------|------|------|------|-------|------|
| GET | `/mods` | `mod.list` | outer | | 模组列表 |
| POST | `/mods` | `mod.download` | outer | | 下载模组 |
| DELETE | `/mods/{id}` | `mod.remove` | outer | `destructive,confirm` | 移除模组 |
| POST | `/mods/{id}/rollback` | `mod.rollback` | inner | `confirm` | 回滚模组 |

### 3.6 更新管理 (updates)

| 方法 | 路径 | 目标 | 层级 | Flags | 说明 |
|------|------|------|------|-------|------|
| GET | `/updates/check` | `update.check` | outer | | 检查更新 |
| POST | `/updates/apply` | `update.apply` | owner | `confirm` | 应用更新 |
| GET | `/updates/policy` | `update.policy` | inner | | 更新策略 |
| PUT | `/updates/policy` | `update.policy.set` | owner | | 修改更新策略 |
| GET | `/updates/verify` | `update.verify` | inner | | 验证更新签名 |

### 3.7 配置管理 (config)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| GET | `/config` | `config.read` | outer | 读取配置 |
| PUT | `/config` | `config.write` | owner | 写入配置 |
| GET | `/config/appearance` | `config.appearance` | outer | 外观设置 |
| PUT | `/config/appearance` | `config.appearance.set` | owner | 更新外观 |
| GET | `/config/region` | `config.region` | outer | 区域设置 |
| PUT | `/config/region` | `config.region.set` | owner | 更新区域 |
| GET | `/config/widget-layout` | `config.widget` | outer | 组件布局 |
| PUT | `/config/widget-layout` | `config.widget.set` | owner | 更新布局 |

### 3.8 AI 网关 (ai)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| POST | `/ai/chat` | `ai.chat` | outer | AI 对话 |
| GET | `/ai/sessions` | `ai.sessions` | outer | 会话列表 |
| POST | `/ai/sessions` | `ai.session.create` | outer | 创建会话 |
| DELETE | `/ai/sessions/{id}` | `ai.session.delete` | outer | 删除会话 |
| GET | `/ai/stream` | `ai.stream` | outer | 流式对话 (SSE) |

### 3.9 搜索与过滤 (search)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| GET | `/search` | `search.query` | outer | 全局搜索 |
| GET | `/search/filters` | `search.filters` | outer | 过滤器列表 |

### 3.10 通知中心 (notices)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| GET | `/notices` | `notice.list` | outer | 通知列表 |
| POST | `/notices/{id}/read` | `notice.read` | outer | 标记已读 |
| GET | `/notices/stream` | `notice.stream` | outer | 通知推送 (SSE) |

### 3.11 世界编辑器 (world)

| 方法 | 路径 | 目标 | 层级 | 说明 |
|------|------|------|------|------|
| GET | `/world/projects` | `world.list` | outer | 项目列表 |
| POST | `/world/projects` | `world.create` | outer | 创建项目 |
| GET | `/world/projects/{id}` | `world.read` | outer | 项目详情 |
| PUT | `/world/projects/{id}` | `world.update` | outer | 更新项目 |
| DELETE | `/world/projects/{id}` | `world.delete` | outer | 删除项目 `confirm` |

### 3.12 凭证管理 (auth)

| 方法 | 路径 | 目标 | 层级 | Flags | 说明 |
|------|------|------|------|-------|------|
| POST | `/auth/use-credential` | `auth.use_credential` | outer | `abstract,localonly,audit` | 抽象凭证使用 |
| GET | `/auth/status` | `auth.status` | outer | | 认证状态 |
| POST | `/auth/consent` | `auth.consent` | outer | | 授权同意 |

> `auth.read_token_file` 和 `storage.protected.read` 永久拒绝直接读取（`direct_read_denied`）。

---

## 4. SSE 事件流

Server-Sent Events 用于实时推送，对齐 `Kind::Event`：

```
GET /api/v1/downloads/progress
GET /api/v1/notices/stream
GET /api/v1/ai/stream
```

事件格式：

```
event: Envelope
data: {"request_id":"...","kind":"Event","target":"download.progress","data":{"id":"d1","percent":42}}

```

---

## 5. 速率限制

| 层级 | 限制 |
|------|------|
| outer | 60 req/min |
| inner | 120 req/min |
| owner | 300 req/min |

超限返回 `429 rate_limited`，携带 `Retry-After` 头。

---

## 6. 与内核集成

### 6.1 Envelope 桥接

HTTP 请求进入后，`api_server` 将其转换为 `Envelope::new(Kind::Request, target)`，
通过 `ApiRegistry::call()` 分发，返回的 `CallResult` 转换为 HTTP 响应。

### 6.2 路由决策

每次请求经过 `api_catalog::route()` 决策：

```rust
route(spec, actor_tier, confirmed, transport, actor_id, target, alias, delegate)
```

- `transport` 始终为 `Transport::InProcess`（HTTP API 不允许远程凭证传输）
- `actor_tier` 由认证 Token 的权限级别决定
- `confirmed` 由 `confirm_token` 校验结果决定

### 6.3 插件 API 代理

`POST /plugins/{id}/invoke` 允许调用插件注册的任意 API：

```json
// Request
{
  "api": "plugin.helper.format",
  "payload": { "text": "hello" }
}

// Response
{
  "request_id": "...",
  "kind": "Response",
  "target": "plugin.invoke",
  "data": { "result": "HELLO" },
  "error": null
}
```

调用经过 `ApiRegistry::call()`，返回 `CallOutcome` 映射为 HTTP 状态码。

---

## 7. OpenAPI Schema

完整 OpenAPI 3.0 规范见 `docs/openapi.yaml`（由 `api_catalog` 自动生成）。

---

*署名: GLM*
