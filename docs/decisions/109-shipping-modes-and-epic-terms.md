# 109：模型交付形态拍板、glm 定性、EOS 嵌入与 Epic 条款

## 1. 用户本轮逐字

「其中的那个翻译，有一个是我自己找模型帮我训练出来的，就是那个文件比较小的
那个，那个我是打算做内置的，另外一个是用来预留好端口，但是不是内置的，然后呢，
这个聚合模型，由于特殊情况，所以说也不是内置的，聚合搜索的选项。如果说在用户
没有安装这个模型的情况下是灰色的不可选择，但是显示，用户可以手动安装，glm
那个是也不是真的有,是因为我让那个模型写的那个模型的型号叫做glm，eos嵌入就行了,
保留epic game s相关的条款,不使用开源许可证」

## 2. 五项采纳（覆盖 108 的"看着接入"形态）

| 原话 | 落地 |
| --- | --- |
| 小文件那个内置 | `mc_mt_en_zh_v1` → `AssetMode::BuiltIn`，`status()["built_in"]` |
| 另一个预留端口、不是内置 | `mc-en-zh-onnx-int8-v5` → `AssetMode::ReservedPort`，`bind` 返回 `reserved_port_only`，不默认绑定 |
| 聚合模型不内置，是聚合搜索选项；没装时灰色不可选但显示，可手动安装 | `modmatch` → `AssetMode::OptionalInstall`；`view_for()` 给 `visible=true` / `selectable=false` / `install_manually=true`；`options()` 带 `always_show` / `default_greyed_when_missing`；`install()` 只翻转声明态；`bind` 未装返回 `not_installed` |
| glm 不是真的有，是型号叫 glm 的模型写的 | `REPO_PACKAGES` 记 `DesignDraftNotReal`；许可声明改：不新增独立开源许可主体、不登记为真实第三方项目；README 内 `> 署名: GLM` / `> 许可: GPL-3.0` 原文保留不覆盖 |
| eos 嵌入，保留 Epic 条款，不使用开源许可证 | `EmbedEosKeepEpicTerms` + `no_open_source_license=true`；许可声明第 1.1 节写明 EOS 相关不以 MIT/Apache-2.0 覆盖、Epic 条款不被本文件/GPL-3.0/MIT 替换豁免 |

108 把三包统一当"声明层、看着接入"，109 把**交付形态**逐项拍死；资源登记、
许可分开与"不加载权重不跑推理"的约束不变。历史台账不重写，本文件补记覆盖。

## 3. UI 语义（聚合搜索选项）

不是隐藏、不是静默可选、不是自动安装：选项**始终显示**，缺失时
`selectable=false`（灰），`install_manually=true`，用户手动安装后
`installed=true` / `selectable=true`，`bind` 才返回 `ok`。CLI 新增
`model-options <slot>` / `model-install <id>` 与 `model-assets options|install`。

## 4. 许可边界变化

- `LICENSE-MODELS.md` 第 1.1 节：EOS 相关**不使用开源许可证**，仅按 Epic
  在线服务开发者协议及服务附录的条款；SDK 本体不在仓库内；`enderlink-bridge`
  自带 MIT `LICENSE` 是既有事实文本原样保留，但不把 EOS SDK 纳入开源许可范围。
  此前 107/108 标的"-eos 二进制适用性未定性"改为**嵌入**，权利边界仍以
  Epic 条款为准。
- 第 1.2 节：`kcu-glm-upload` 是型号名 `glm` 的代工模型写出的设计稿，
  **不是真实存在或已集成的第三方项目**，不新增"署名 GLM 的 GPL-3.0 项目"
  这一外部依赖；README 建议改 `api::v1` 仍未被授权。
- `mc_mt_en_zh_v1` 的 CC BY-NC-SA 4.0 (CFPA) 语料边界**不变**：NC 限制只
  及于语料及其衍生内容，不扩展到 GPL 代码；商用授权仍未解决。内置只是
  交付形态，不等于已启动推理。
- `mc-en-zh-onnx-int8-v5` 许可标注不一致、按实际来源模型卡补写的口径不变。
- `modmatch` 代码按主仓 GPL-3.0、`data/` 再分发条款待核的口径不变。

## 5. 验证

- `cargo test --offline --lib`：**1014 / 0**（105 的 998 + 106 的 7 +
  108 的 5 + 109 的 4）
- `cargo check --offline --lib` 零 warning；build / Win GNU / 49 守卫 /
  CI 三静扫 / CLI 实跑见最终回复
- `api::v1` 仍 4 条 `pub use`；Cargo.toml / Cargo.lock / vendor/ 零 diff；
  零新增 crate。

## 6. 返工留痕

- **E443** 108 的 CLI 夹具断言 `bind model.rank modmatch = ok`，109 下应为
  `not_installed`；按需求变更改夹具并补 `cli_109` 整组断言，实现零改动、
  断言强度不降。
- **E444** 新 CLI 测试读 `model-assets list` 的 `mode` 字段时 unwrap None：
  `list` 首版漏带 `mode`；补字段后通过，属新增展示字段，行为其余零变化。
- **E445（客观阻塞延续 E437/E439/E442）** 推送凭据 401，无认证只读 public
  ref 正常；本地提交完成但远端推送与 ALL_MATCH 复验无法完成，不伪造结果。

## 7. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 三包形态、六包处置表、灰色显示+手动安装语义、EOS 条款与 glm 定性、许可声明覆盖、1014/0、49 守卫、API 稳定面零改动、零新增 crate、CLI 实跑 |
| 已失败 | E443、E444、E445 全留痕 |
| 未证实 | onnx-v5 实际来源模型卡与许可、modmatch `data/` 再分发条款、EOS 嵌入在本项目中的最终合规确认、CC BY-NC-SA 语料商用授权 |
| 未启动 | 权重加载、ONNX 推理、SentencePiece、翻译记忆、排序宿主、补丁包合并、模型文件移动、远端推送 |

## 8. 未发通过标记

存在已失败 / 未证实 / 未启动项，按 `00:245` 不发通过标记、不附两个哈希。
