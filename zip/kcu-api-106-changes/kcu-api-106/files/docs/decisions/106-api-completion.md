# 106 登记：API 完善（契约元数据 / 统一调用管线 / 待确认队列 / 覆盖面补齐）

## 1. 用户本轮指令

「完善api」

按上一轮（105）的 API 目录与安全路由闸门继续完善：目录条目不再只是
`(id, domain, tier, flags)` 四元组，而是每条都有可读契约；调用不再只有
`check` / `delete` / `credential_use` 三个硬编码入口，而是统一走
`invoke`；确认流程补上待确认队列；未覆盖的启动器功能模块补齐 API 面。

## 2. 时间戳

开工 `Sat Dec 19 22:19:23 CST 2026`。

## 3. 本轮改动

| 文件 | 改动 |
| --- | --- |
| `src/plugins/api_catalog.rs` | 新增 12 个功能域 × 8 条 = 96 条 API（firstrun / popup / search / widget / studio / consent / region / generator / integrity / stats / extension / launch），原 271 条一条未改；合计 367 条 / 40 域 |
| `src/plugins/api_docs.rs` | 新增：每条 API 的 `summary` / `params` / `returns` / 稳定性（outer=stable、inner=beta、core=internal），`validate_docs()` 双向 fail-closed 校验，`describe()` 合并 spec 与 doc |
| `src/plugins/api_invoke.rs` | 新增：统一调用请求 `ApiCall`、统一响应字段、`HandlerRegistry`（只允许注册目录内 id，未实现如实返回 `not_implemented`）、17 个纯内存内置处理器（构建信息、健康探测、路由表/层级查询、CLI 命令表、模型槽位、翻译/排序契约、诊断健康、设置/路径校验等） |
| `src/plugins/inner_route.rs` | 新增 `PendingConfirmation` 待确认队列、`invoke` / `invoke_with`（闸门 → 待确认/拒绝 → 核心抽象调用 → 状态控制 API → 处理器分发）、`pending_list`、`approve_pending`；状态与契约快照补 docs / implemented / pending 字段 |
| `src/plugins/cli.rs` | `secure` 新增 `api <id>`、`invoke <actor> <api> [target] [transport] [params]`、`pending <actor>`、`approve <owner> <pending-id>`；`selftest` 追加 invoke 往返步骤 |
| `src/plugins/mod.rs` | 导出 `api_docs` / `api_invoke` 与 `PendingConfirmation` |
| `docs/api/api-reference.md` | 由 `scripts/api_reference.py` 生成的 367 条 API 参考（概览、分层、标记、响应字段、内置处理器、按域总表） |
| `scripts/api_reference.py` / `scripts/api_docs_guard.py` | 生成脚本 + 守卫，CI `scan` 挂 `api_docs_guard` |
| `tests/secure_api_surface.rs` | 集成测试：从 crate 公共面走通 describe → invoke → pending → approve → invoke |

## 4. 行为约束（沿用 105，未放松）

- 硬禁在前：`deny_all` → `direct_read_denied` → `selfdeny`（含别名与委托链尾）
  → core 非抽象 → 非本机 transport → owner → 未认证内层 → 需确认。
- 确认控制类 API（`security.confirm.one` / `approve_all` / `revoke_all`）
  自身不再要求二次确认，但仍由 `owner` 标记与处理函数做 owner 校验；
  插件调用仍返回 `plugin_cannot_confirm` 或 `denied_owner_only`。
- 待确认条目按 `actor + api + target` 派生 UUID v5 幂等 id，重复调用累加
  `count`；owner 与已认证内层看完整目标，外层只看到目标摘要。
- 核心层调用只返回 `performed=true` 与 `token=null`，只允许
  `in_process` / `own_local_broker`，并写审计行。
- 未注册处理器的 API 在通过闸门后返回 `ok=false, code=not_implemented`，
  不伪造成功；`invoke` 响应固定包含 `ok/allowed/code/decision/api/tier/request_id/audit_seq/result`。
- 参数负载上限 64 KiB，超限返回 `bad_params`。
- 零新增 crate；`api::v1` 7 符号 / 4 条 `pub use` 未动；`Cargo.toml` / `Cargo.lock` / `vendor/` 未动。

## 5. 验证

- `cargo test`：lib 1018 / 0，集成段全绿（新增 `secure_api_surface` 1 条）。
- `python3 scripts/api_reference.py` → `API_REFERENCE_OK apis=367 domains=40 handlers=17`。
- `python3 scripts/api_docs_guard.py` → `API_DOCS_GUARD_OK`。
- 既有守卫：`secure_api_guard.py` 的目录/路由/状态机断言保持通过（除仓库基线
  `LICENSE` 字节数与历史守卫的 `license_changed` 外，未新增失败）。

## 6. 未启动

- 96 条新增 API 只完成了目录 + 契约 + 路由接入，真实宿主后端（文件/网络/
  进程/UI）仍未接线，调用会如实返回 `not_implemented` 或经状态控制层处理。
- 待确认队列为进程内状态，未跨进程持久化；签名轮换、真实凭据后端仍为后续项。

## 9. 自我批判

- 内置处理器只覆盖 17 条纯内存 API，其余条目仍依赖后续宿主实现；没有把
  `not_implemented` 包装成成功，但「完善」仍主要是契约与管线层，不是 367 条
  全部可执行。
- 历史守卫（`behavior_chains_guard` 等）以 `git status --porcelain -- src/` 判
  「src 零 diff」，在未提交工作区会报 `src_changed`；这是守卫假设提交后运行，
  不属于本轮代码回归，提交后复跑确认。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 367 API / 40 域全部有契约文档；统一 `invoke` 管线与待确认队列可跑通；CLI 四命令与集成测试通过；1018 lib 测试全绿；`api_docs_guard` 通过 |
| 已失败 | 无功能返工；基线 `LICENSE` 字节数导致 5 个历史守卫 `license_changed` 属既有状态，未改动 LICENSE |
| 未证实 | 真实宿主后端接线、跨进程确认持久化、Windows 目标实跑 |
| 未启动 | 367 条 API 的完整可执行实现、确认队列落盘、真实凭据后端 |
