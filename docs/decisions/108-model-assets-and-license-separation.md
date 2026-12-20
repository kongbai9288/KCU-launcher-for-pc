# 108：模型入库、单写许可声明、分开处理与资源声明层接入

## 1. 用户本轮逐字

「直接把那个模型，放在仓库当中，咱们单写一个许可证，然后分开就行。还有这些实际上都是我让其他模型去代工的。你可以直接接入，也可以看着接入」

## 2. 采纳

| 原话 | 落地 |
| --- | --- |
| 直接把那个模型放在仓库当中 | 模型已在远端 `main` 的 `zip/` 下（216 文件 / 263,484,116 字节），本轮不移动、不复制、不下载 239 MB 权重到本地工作区；按用户口径保留在仓库中 |
| 单写一个许可证，然后分开 | 新增根 `LICENSE-MODELS.md`：独立汇集声明，代码 GPL-3.0 与资源各许可分开，NC 限制不及于代码，不合并为一个 GPLv3 衍生作品 |
| 我让其他模型去代工的 | 来源说明写进许可声明与各轮记录：这些包由所有者委托其他模型代工产出；代工事实不改变上游许可条件，各包 README / model card / LICENSE / 署名原样保留 |
| 可以直接接入，也可以看着接入 | 采用「看着接入」：新增 `src/plugins/model_assets.rs` 声明层，把三包资源登记到 102 的两个模型槽位；不加载权重、不跑推理、不编造译文/打分 |

## 3. 与 106 的关系（覆盖，不重写历史）

106 把「不给」解读为**真模型不给**，`pending_model` 原样保留、`models.rs` 零改动。
本轮用户明确模型已可接入，故该解读由 108 覆盖：新增**资源声明层**，但
真实推理仍是 `runtime_unstarted`，102 的 `pending_model` 确定性回退**不变**。
历史台账按既有规则不重写，本文件补记覆盖。

## 4. 许可分开的边界

- 根 `LICENSE` 保持 GNU GPL v3（仅第 3 版），远端实名版为准；本轮未改。
- `LICENSE-MODELS.md` 逐包列许可与署名：`enderlink-bridge` MIT（自带全文）、
  `glm` GPL-3.0 署名 GLM、`kcu-api-106-changes` 随主仓 GPL-3.0、
  `modmatch` 代码按主仓 GPL-3.0 且 `data/` 再分发条款待核。
- 重点 `mc_mt_en_zh_v1`：`model_card.json` 自报语料
  **CC BY-NC-SA 4.0 (CFPA) + 各模组自身 LICENSE**、`advice` 商用需自行确认/
  换自建语料；CFPA 官方与仓库 README 均确认该许可。GNU/CC 口径：GPLv3 与
  CC BY-NC-SA 4.0 不兼容，CC 对 GPLv3 的单向兼容只覆盖 BY-SA 4.0 不含
  BY-NC-SA，仅独立汇集各自保留许可可并存；免费下载不等于用途必然非商业。
  因此 NC 限制只及于该语料与其衍生内容，不扩展到 GPL 代码，也不把语料
  合并成一个以 GPLv3 发布的衍生作品；商用授权**仍未解决**。
- `mc-en-zh-onnx-int8-v5` 包内无 LICENSE / model card；联网核到 OPUS-MT 官方
  CC-BY 4.0 与 HF 模型卡 apache-2.0 两说，标注不一致，按实际来源模型卡
  确认后再补写，本轮不自行指定许可、不追加署名。
- `-eos` 二进制按 Epic 开发者协议 3.1 的不可再许可 / 与视频游戏相关应用
  限制独立保留，适用性未定性，不并入 GPL 代码。
- glm README 建议改 `api::v1` 新增 3 个 `pub use`，许可声明明确**不授权**该
  改动；`api::v1` 仍 4 条 `pub use`。

## 5. 接入层（声明，不是执行）

`src/plugins/model_assets.rs`：`MODEL_ASSETS` 三条（`mc-en-zh-onnx-int8-v5` /
`mc_mt_en_zh_v1` → `model.translate`，`modmatch` → `model.rank`），
`ModelAssetRegistry` 提供 `bind` / `for_slot` / `status` / `contract` /
`snapshot`；`contract()` 沿用 103 契约形状（翻译保持请求顺序、排序 index 指
提交时下标）。CLI 加 `model-assets list|status|slot|bind|contract`，
102/103/104/105/106 命令一条未删。`mod.rs` 导出新模块，`Cargo.toml` /
`Cargo.lock` / `vendor/` 零 diff，`api::v1` 零改动，**零新增 crate**。

`ready_asset` ≠ `ready_model`：资源已声明，四个宿主钩子
（ONNX 会话 / SentencePiece / 翻译记忆 / 排序宿主）全部 `runtime_unstarted`；
不编造译文或打分。

## 6. 验证

- `cargo test --offline --lib`：**1010 / 0**（105 的 998 + 106 的 7 + 108 的 5）
- `cargo check --offline --lib`：零 warning
- 49 守卫 0 FAIL（新增 `model_assets_guard.py`）
- CI 三静扫：`NO_CREDENTIAL` / `NO_EXPLANATORY` / `NO_HARDCODE`
- CLI `model-assets` 五组实跑符合预期
- 两仓逐文件比对、zip 重打与 401 阻塞状态见最终回复

## 7. 返工留痕

- **E438** 新模块测试里误用 `Self::for_slot`（测试模块无该关联项），编译
  E0433；改 `ModelAssetRegistry::for_slot`，仅测试命名，行为零变化。
- **E439（客观阻塞延续 E437）** 推送凭据 401，连只读 ref 也 401；本地提交
  完成但远端推送与 ALL_MATCH 复验无法完成，不伪造结果。
- **E440** 守卫首版两处锚点不匹配：许可文件换行拆开了「非商业（NC）限制
  只及于相应/资源本身」；`src` 全量中文扫描命中历史 `api.rs` 的既有中文。
  按实修正锚点为连续子串、中文扫描只核新模块，未降验收强度。
- **E441** 49 守卫首跑 4 个 `src_changed` FAIL（`behavior_chains_guard` 等
  以 `git status --porcelain -- src/` 判零 diff，假设提交后运行）。本地提交
  `7707185` 后复跑 **49 守卫 0 FAIL**，属执行顺序，未改守卫。
- **E442** 107 轮 401 表述需精确化：带旧 token 的只读 ref 也 401，但
  **无认证只读 public ref 正常**（`e7a71ec` / `d649f66`）；即凭据失效而非
  仓库不可读。写操作仍需认证，一次 `api_push.py` 实测 `401 Bad credentials`，
  本地提交完成、远端推送未完成，不伪造结果。

## 8. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 许可分开声明落盘、三包资源登记到两槽位、许可边界与 106 覆盖留痕、1010/0、49 守卫、API 稳定面零改动、零新增 crate、CLI 实跑 |
| 已失败 | E438、E439（401 阻塞延续） |
| 未证实 | onnx-v5 实际来源模型卡与许可、modmatch `data/` 再分发条款、`-eos` 二进制适用性、CC BY-NC-SA 语料商用授权 |
| 未启动 | 权重加载、ONNX 推理、SentencePiece、翻译记忆、排序宿主、补丁包合并、模型文件移动、远端推送 |

## 9. 未发通过标记

存在已失败 / 未证实 / 未启动项，按 `00:245` 不发通过标记、不附两个哈希。
