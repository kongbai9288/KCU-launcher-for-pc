# KCU Launcher REST API — 集成说明

> **署名**: GLM  
> **许可**: GPL-3.0  
> **基础项目**: [KCU-launcher-for-pc](https://github.com/kongbai9288/KCU-launcher-for-pc)

---

## 目录结构

```
kcu-api/
├── docs/
│   └── API_DESIGN.md          # 完整 API 设计规范文档
├── src/
│   └── api_server/
│       ├── mod.rs             # 模块入口 + ApiServer 主结构
│       ├── router.rs          # 路由器 + 路由匹配 + 权限检查
│       ├── models.rs          # 数据模型 (Instance/Plugin/DownloadTask 等)
│       ├── auth.rs            # 认证 + TokenStore + ActorTier
│       ├── middleware.rs      # 速率限制 + 确认存储
│       ├── errors.rs          # 统一错误类型和错误码
│       └── handlers/
│           ├── mod.rs         # 处理器入口
│           ├── system.rs      # 系统 API (info/health/stats/diagnostics/shutdown)
│           ├── instance.rs    # 实例 API (list/create/read/update/delete/launch/stop/...)
│           ├── plugin.rs      # 插件 API (list/catalog/load/unload/invoke/certify/...)
│           ├── download.rs    # 下载 API (history/create/read/cancel/sources)
│           ├── update.rs      # 更新 API (check/apply/policy)
│           ├── config.rs      # 配置 API (read/write/appearance/region)
│           ├── ai.rs          # AI 网关 API (chat/sessions)
│           ├── search.rs      # 搜索 API (query/filters)
│           ├── notice.rs      # 通知 API (list/read)
│           └── world.rs       # 世界编辑器 API (projects CRUD)
├── demos/
│   └── server.py              # 可运行的 Python FastAPI 演示服务
├── tests/
│   └── test_api.sh            # API 测试脚本
└── README.md                  # 本文件
```

---

## Rust 代码集成步骤

### 1. 将 `api_server` 模块放入项目

将 `src/api_server/` 目录复制到 KCU-launcher-for-pc 项目的 `src/` 目录下。

### 2. 注册模块

在 `src/lib.rs` 中添加:

```rust
pub mod api;
pub mod core;
pub mod dispatcher;
pub mod lightweight;
pub mod updater;
pub mod plugins;
pub mod api_server;  // <-- 新增
```

### 3. 导出公共 API

在 `src/api.rs` 的 `v1` 模块中添加:

```rust
pub mod v1 {
    pub use crate::core::asynk::CancelToken;
    pub use crate::core::envelope::{Envelope, Kind};
    pub use crate::core::popup::{CloseAction, PopupOpenError, PopupRegistry};
    pub use crate::core::client_ai::ClientAiGate;
    pub use crate::api_server::{ApiServer, ApiConfig, Router};  // <-- 新增
}
```

### 4. 添加依赖

在 `Cargo.toml` 的 `[dependencies]` 中确认已有（当前依赖已足够）:

```toml
serde_json = "1.0"
anyhow = "1.0"
uuid = { version = "1.18", features = ["std", "v5"] }
semver = "1.0"
```

无需额外依赖。HTTP 服务器框架（如 `axum` 或 `actix-web`）可在后续集成时添加，
当前模块设计为与传输层解耦。

### 5. 使用示例

```rust
use kcu_core::api_server::{ApiServer, ApiConfig};
use kcu_core::plugins::api_registry::ApiRegistry;

fn main() {
    let mut registry = ApiRegistry::new();
    // 注册内核 API...
    
    let config = ApiConfig {
        host: "127.0.0.1".to_string(),
        port: 9876,
        auth_token: None, // 开发模式
        ..Default::default()
    };
    
    let server = ApiServer::new(config, registry);
    
    // 处理请求
    let (status, envelope) = server.handle_request(
        "GET",
        "/api/v1/system/info",
        &serde_json::json!({}),
        None,
    );
    
    println!("HTTP {}: {}", status, envelope.to_json_string().unwrap());
}
```

---

## Python 演示服务

### 运行

```bash
pip3 install fastapi uvicorn
python3 demos/server.py
```

服务启动后:
- API 基地址: `http://127.0.0.1:9876/api/v1`
- Swagger 文档: `http://127.0.0.1:9876/docs`
- 认证: 开发模式已关闭（所有请求视为 Owner）

### 测试

```bash
# 系统信息
curl http://127.0.0.1:9876/api/v1/system/info

# 健康检查
curl http://127.0.0.1:9876/api/v1/system/health

# 创建实例
curl -X POST http://127.0.0.1:9876/api/v1/instances \
  -H "Content-Type: application/json" \
  -d '{"name":"my-instance","version":"1.16.5"}'

# 列出实例
curl http://127.0.0.1:9876/api/v1/instances

# 删除实例（需要确认）
curl -X DELETE http://127.0.0.1:9876/api/v1/instances/{id}
# → 返回 409 + confirm_token
curl -X DELETE http://127.0.0.1:9876/api/v1/instances/{id} \
  -H "Content-Type: application/json" \
  -d '{"confirm_token":"xxx"}'

# AI 对话
curl -X POST http://127.0.0.1:9876/api/v1/ai/chat \
  -H "Content-Type: application/json" \
  -d '{"message":"你好","session_id":""}'

# 搜索
curl "http://127.0.0.1:9876/api/v1/search?q=test"

# 加载插件
curl -X POST http://127.0.0.1:9876/api/v1/plugins/load \
  -H "Content-Type: application/json" \
  -d '{"plugin_id":"helper","name":"Helper Plugin","version":"1.0.0"}'
```

---

## 设计要点

### 信封格式

所有响应使用统一的 `Envelope` 格式，对齐内核 `core::envelope::Envelope`:

```json
{
  "request_id": "fb682a9c-378d-5faf-919a-502fb45585db",
  "kind": "Response",
  "target": "instance.list",
  "data": { ... },
  "error": null
}
```

### 三层安全模型

| 层级 | ActorTier | 可访问 API |
|------|-----------|-----------|
| Outer | `outer_plugin` | 所有 Outer 层 API |
| Inner | `certified_inner` | Outer + Inner |
| Core | `owner` | 全部（含 Core） |

### 确认机制

破坏性操作（`destructive` + `confirm` flags）需要两步:
1. 首次请求 → `409` + `confirm_token`
2. 携带 `confirm_token` 重新请求 → 执行

### 路由决策

每个请求经过 `api_catalog::route()` 等价的决策流程:
- `transport` 始终为 `in_process`
- `actor_tier` 由认证 Token 决定
- `confirmed` 由 `confirm_token` 校验决定
- `selfdeny` 检查防止插件操作自身

---

*署名: GLM*
