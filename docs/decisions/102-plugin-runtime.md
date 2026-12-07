# 102 登记：插件运行时（跨插件通信 / CLI / 模型槽位）

| 项 | 值 |
| --- | --- |
| 新增模块 | `src/plugins/` 下 9 个文件（util / bus / own_registry / window_overlay / i18n / host_bridge / models / runtime / cli） |
| 可执行 | `src/bin/kcu_pluginctl.rs`（20 命令，JSON 输出，坏输入退出码 2） |
| 公共面 | `src/plugins/mod.rs` 模块声明与 re-export；`api::v1` 4 行 `pub use` 原样未动 |
| 守卫 | `scripts/plugin_runtime_guard.py`（CI 第 44 步） |
| 示例 | `tests/plugin_runtime.rs` 两插件端到端流程 |
| 文档 | 公仓 `kculauncherpc/plugin-runtime-contract.md`、`round-102-plugin-runtime.txt` |
| 第三方 | 零新增 crate；复用 uuid / semver / serde_json / ed25519-compact / hex / libloading |
| 不动 | `src/plugins/api_registry.rs`（101 原样）、LICENSE、语言包、演示页、Cargo.toml、vendor/ |

## 2. 时间戳

承接 101 工作段，`Sun Dec  6 23:32:33 CST 2026` 起。

## 9. 自我批判

首版给含 `Envelope` 的 3 个结构体 derive `PartialEq/Eq`，编译报
`Envelope` 两者皆无（101 的 `CallResult` 本就只 Debug+Clone），改回
Debug+Clone。窗口保留判断初版复用 `util::is_withheld`，误把宿主主窗口
`host.main` 拦掉，连带 8 个测试失败，改为窗口专用 `reserved_window` 只拦
两个 core 家族。CLI `own keys` 初版强制要 key，命令实际只给 owner，改为
单独分支。别名初版把「有别名表的插件的短名」一律当别名，导致 broadcast
给短名订阅者失败；按「不破坏功能」改成 `@name` 显式别名、普通名宽松。
集成测试 unload 后 owner_count 断言写 1（实际 0）、别名断言批量替换误伤
另一处测试，均逐行修正。3 个 unused import 清掉，最终零 warning。
**E410–E416 七处返工全部修实现/夹具并留痕**，未改验收强度、未删守卫、
未动稳定面与演示页。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 53 单模块单测 + 2 集成测试、全量 lib 936/0、44 守卫、CLI 实跑、零新增 crate、零 warning |
| 已失败 | E410–E416 七处返工，全修 |
| 未证实 | 真实 `.dll` 加载、MSVC / Win7、WASM 隔离、GPL 插件边界的法律结论 |
| 未启动 | init 调用、vtable 桥接、清单 schema、锁位接线、真模型接入、安装可选组件、任务栏进度条 |
