# 100 模块登记

| 项 | 值 |
| --- | --- |
| 模块 | `src/core/mod_download.rs` |
| 归属 | 下载域 · 模组下载页数据层 |
| 范围 | 第 34 条与同段延续项（35–76 行范围内与下载页直接相关者） |
| 守卫 | `scripts/mod_download_guard.py`（CI 第 42 步） |
| 接线 | `src/core/mod.rs`、`src/core/boot.rs`、`Cargo.toml` 零改动 |
| 文案 | `demos/lang/zh-CN.js` / `en-US.js` 的 `t.0660` / `t.0661`，src 只存 ASCII i18n key |
| 交付记录 | 公仓 `kcuairound` → `kculauncherpc/round-100-mod-download.txt` |
| 状态 | 数据层已落；真实网络请求、UI 渲染、模型聚合、真实文件落盘未启动 |

## 2. 时间戳

开工 `Sun Dec  6 14:59:16 CST 2026`。

## 9. 自我批判

首轮把 34 延续段里的「热门模组首条排序」「翻译动效状态机」「历史速览排序依据」「回到上一次触发条件」四项漏做，读 1.txt 全文逐条核对后补齐，实现与单测一并追加，未改验收强度。`i18n_guard` 首跑命中两处 src 中文硬编码，按既有口径迁到语言包，src 改存 key，语言包两档同时补键保持结构一致。`feature_locations_guard` 首跑报 `module_missing mod_download.rs`，按既有守卫口径在本文件逐字登记，不塞进 093 历史快照。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 模块 48 单测、全量 lib、42 守卫、CI 三 job、Win GNU 交叉编译、零新增第三方 |
| 已失败 | 首跑夹具预期错 2 处、守卫锚点 3 处、i18n 硬编码 2 处，均已修并留痕 |
| 未证实 | 真实 `.dll` 插件加载、MSVC 目标、Win7 运行时、子进程隔离、模型聚合效果 |
| 未启动 | 真实网络请求、UI 渲染、真实文件落盘、翻译模型接入 |
