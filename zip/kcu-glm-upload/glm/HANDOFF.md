# KCU Launcher PC — API 与内核扩展设计交接文档

> 署名：**GLM**
> 交接日期：2026-12-12
> 目标仓库：`kongbai9288/KCU-launcher-for-pc`（分支 `main`，目录 `glm/`）
> 说明：本目录内容为**设计稿与参考实现**，供后续集成评估使用，尚未与原仓库 `src/` 主线合并，接收方需自行审查、裁剪与集成。

---

## 一、这是什么

本目录是基于 KCU Launcher PC 现有架构（Rust）设计的一整套**对外 API 层 + 安全子系统**参考实现。原项目已有内部信封消息系统（`core::envelope`）、插件 ABI 与 API 注册表（`plugins/`）、调度器、更新器，但缺少对外 HTTP REST API 层与配套的安全防护。

本次设计在同一架构风格下，分五个阶段逐步产出：

| 阶段 | 子系统 | 状态 |
|------|--------|------|
| 1 | 基础 REST API（12 域 / 41 端点） | 完成并验证 |
| 2 | 边缘区 Edge Zone + 安卓式细权限系统 | 完成并验证 |
| 3 | 自检层 Diagnostics Layer | 完成并验证 |
| 4 | 内核层 Kernel Guard（崩溃转退出码 + 凭证防泄露） | 完成并验证 |
| 5 | 内核缓存层（防过长 + 自动销毁 + 威胁降速） | 完成并验证 |

所有设计均署名 GLM，采用信封格式对齐内核 `Envelope`，遵循原项目的三层安全模型（Outer / Inner / Core）与 `Transport::local_only()` 约束。

---

## 二、目录结构

```
glm/
├── HANDOFF.md                      # 本交接文档
├── README.md                       # 集成说明总览
├── docs/
│   ├── API_DESIGN.md               # API 设计规范（41 端点）
│   ├── api_overview.html           # 基础 API 架构总览（可视化）
│   ├── edge_perms_overview.html    # 边缘区 + 权限系统总览（可视化）
│   ├── diagnostics_overview.html   # 自检层总览（可视化）
│   ├── kernel_overview.html        # 内核层总览（可视化）
│   └── kernel_cache_overview.html  # 内核缓存层总览（可视化）
├── src/
│   ├── api_server/                 # 阶段1：REST API 服务器（14 个 .rs）
│   │   ├── mod.rs / router.rs / models.rs / auth.rs / middleware.rs / errors.rs
│   │   └── handlers/               # 11 个域处理器
│   ├── edge/                       # 阶段2：边缘区（5 个 .rs）
│   │   └── mod.rs / gateway.rs / discovery.rs / sync.rs / cache.rs
│   ├── permissions/               # 阶段2：细权限系统（5 个 .rs）
│   │   └── mod.rs / catalog.rs / manifest.rs / runtime.rs / audit.rs
│   ├── diagnostics/                # 阶段3：自检层（5 个 .rs）
│   │   └── mod.rs / checks.rs / runner.rs / report.rs / rules.rs
│   └── kernel/                     # 阶段4+5：内核层与内核缓存层（9 个 .rs）
│       └── mod.rs / exit_code.rs / scrubber.rs / vault.rs /
│           panic_handler.rs / guard.rs /
│           cache.rs / auto_destruct.rs / throttle.rs
├── demos/                          # 可运行的 Python FastAPI 演示服务
│   ├── server.py                   # 基础 API（端口 9876）
│   ├── server_edge_perms.py        # 边缘区 + 权限（端口 9877）
│   ├── server_diagnostics.py       # 自检层（端口 9878）
│   ├── server_kernel.py            # 内核层（端口 9879）
│   └── server_kernel_cache.py      # 内核缓存层（端口 9880）
└── tests/
    └── test_api.sh                 # API 冒烟测试脚本
```

共 **54 个文件**，约 688 KB。

---

## 三、各子系统要点

### 1. 基础 REST API（`src/api_server/`）
- **41 个端点**，覆盖 system / instances / plugins / downloads / updates / config / ai / search / notices / world / auth 共 12 域
- 响应统一信封格式：`request_id / kind / target / data / error`
- 三层安全：Outer / Inner / Core，对齐 `api_catalog::ApiTier` 与 `ActorTier`
- 确认机制：破坏性操作返回 409 + `confirm_token`，携带 token 重试才执行
- selfdeny 规则：插件不能卸载自身；凭证操作仅限 `in_process` 传输

### 2. 边缘区 + 细权限（`src/edge/`、`src/permissions/`）
- 边缘网关：5 层代理决策（启用→配对→黑名单→权限→限速），13 个 API 永久黑名单
- 设备发现：配对状态机（discover→pair→transfer→close），6 位配对码 + 60s TTL
- 跨设备同步：5 个同步域，Push/Pull/Bidirectional + 4 种冲突策略
- 权限系统：34 条权限 / 10 组 / 4 级（Normal / Dangerous / Signature / Special），对齐 Android 权限模型
- 运行时请求 + Manifest 声明 + 审计日志（对齐 AppOps）

### 3. 自检层（`src/diagnostics/`）
- 46 条检查 / 6 个域（core / api / permissions / edge / security / runtime）
- 执行引擎：拓扑排序、依赖跳过；报告系统 + 12 条架构不变式
- 14 个 API 端点；演示中 45 条检查执行结果 44 pass / 1 warn / 0 fail

### 4. 内核层（`src/kernel/` 前半）
- 38 条退出码 / 12 分类（credential 60-63、permission 50-52、memory 70-72 等）
- 崩溃处理：`catch_unwind` + panic hook，退出码从**原始消息**推断（擦除后关键词已消失）
- 凭证擦除：5 种模式（Bearer / UUID / Base64 / 环境变量 / 路径）
- 安全金库：Drop 零化 + 常量时间比较 + 过期自动零化 + 安全退出
- 内核守卫：`protect()` 包裹主循环 + 重启策略

### 5. 内核缓存层（`src/kernel/` 后半）
- **内核缓存**：防过长（单条 >256KB 拒绝）+ Key 长度限制 + 凭证检测拒绝 + TTL 过期 + LRU 淘汰（五级优先级）+ Drop 零化
- **自动销毁**：倒计时清理 + 7 种触发（凭证泄露 / 权限违规 / 外部威胁 / 紧急信号等）+ 4 级销毁 + 4 遍覆写（对齐 DoD 5220.22-M）
- **威胁降速**：三级保护模式（Normal / Degraded / Lockdown）+ 断路器 + 5 种威胁检测；外部威胁时降低第三方（200ms）与 MCP（500ms）速度，内部 Owner 调用无延迟、不受 Lockdown 影响

---

## 四、集成指南（供接收方参考）

### Rust 主线集成
1. 将 `src/` 下各子目录复制到原仓库 `src/` 对应位置
2. 在 `src/lib.rs` 添加：
   ```rust
   pub mod api_server;
   pub mod edge;
   pub mod permissions;
   pub mod diagnostics;
   pub mod kernel;
   ```
3. 内核守卫在 `main.rs` 使用：
   ```rust
   let guard = KernelGuard::new(GuardConfig::production());
   guard.install_hooks();
   let result = guard.protect(|| run_app());
   std::process::exit(result.exit_code);
   ```
4. 注意：Rust 代码中的正则替换函数为**简化实现**（不依赖 `regex` crate），正式集成时建议替换为 `regex` crate；`Cargo.toml` 需按需补充 `serde_json`、`regex`、`tokio` 等依赖。

### Python 演示服务
- 依赖：`fastapi`、`uvicorn`、`pydantic`
- 各服务独立端口（9876-9880），可直接 `python3 demos/server_xxx.py` 启动
- 访问 `/docs` 查看 Swagger 文档
- 仅用于 API 行为验证，**不可用于生产环境**

---

## 五、测试状态

所有演示服务均已启动并完成端到端验证：

| 子系统 | 端点数 | 验证结果 |
|--------|--------|----------|
| 基础 API | 41 | 全部通过 |
| 边缘区 + 权限 | 27 | 全部通过 |
| 自检层 | 14 | 全部通过 |
| 内核层 | 19 | 全部通过 |
| 内核缓存层 | 30 | 全部通过 |

内核缓存层攻击场景模拟（8 步）验证：洪流请求→认证失败→权限拒绝→凭证泄露→Lockdown + 自动销毁→第三方/MCP 被拒绝→内部仍允许→恢复 Normal，全部符合预期。

Rust 单元测试合计：内核层 33 个 + 内核缓存层 37 个 + 其余模块若干。

---

## 六、已知事项 / 待接收方处理

1. **未接入主线**：本目录为独立设计稿，未修改原仓库 `Cargo.toml`、`lib.rs`、`api.rs`，需接收方按需合并。
2. **简化实现**：Rust 侧正则替换为手写简化版，正式使用建议替换为 `regex` crate。
3. **依赖声明**：演示服务的 Python 依赖需接收方自行安装（`pip install fastapi uvicorn pydantic`）。
4. **安全审查**：涉及凭证、崩溃、权限的代码上线前需做完整安全审计。
5. **署名**：所有文件署名 GLM，保留原样；如需调整署名请接收方自行处理。

---

## 七、文件校验

上传采用增量方式：`glm/` 目录为本次新建，仓库中原本不存在，全部 54 个文件均为新增，不会覆盖原有任何文件。

— 交接完毕，署名 GLM —
