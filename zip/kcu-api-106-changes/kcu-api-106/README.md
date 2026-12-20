# KCU launcher API 增量改动包（106）

基于提交 `1dc181f`（更新 LICENSE）之上的单个增量提交，仅包含本次改动，不含仓库其余文件。

## 内容

| 路径 | 说明 |
| --- | --- |
| `0001-api-completion.patch` | `git format-patch` 格式补丁，可用 `git am` 或 `git apply` 直接应用 |
| `changed-files.txt` | 本次改动的 12 个文件清单 |
| `files/` | 上述 12 个文件的完整最终版本，按仓库相对路径存放，可直接覆盖 |

## 应用方式

```bash
git apply --check 0001-api-completion.patch   # 先校验
git am 0001-api-completion.patch              # 或 git apply 0001-api-completion.patch
```

也可直接复制 `files/` 下的文件覆盖到仓库对应路径。

## 改动摘要

- `src/plugins/api_catalog.rs`：新增 12 个域共 96 条 API（271 → 367 条，28 → 40 域），原有条目未改。
- `src/plugins/api_docs.rs`（新增）：367 条 API 的契约文档，双向校验 `validate_docs()`，`describe()` 合并路由规格。
- `src/plugins/api_invoke.rs`（新增）：统一调用管线与 `HandlerRegistry`（17 个纯内存处理器，未接线 API 返回 `not_implemented`）。
- `src/plugins/inner_route.rs`：`invoke` / `invoke_with`、待确认队列（幂等 `pending_id`、`approve_pending`）、状态与契约快照字段。
- `src/plugins/cli.rs`：`secure api|invoke|pending|approve` 命令与自检往返。
- `src/plugins/mod.rs`：导出新模块。
- `scripts/api_reference.py`、`scripts/api_docs_guard.py`、`docs/api/api-reference.md`、`docs/decisions/106-api-completion.md`、`.github/workflows/ci.yml`、`tests/secure_api_surface.rs`：文档生成、守卫、CI 步骤与集成测试。
