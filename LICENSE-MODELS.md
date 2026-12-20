# 模型与语料资源：独立许可声明（与代码许可证分开）

本文件只声明本仓库内**模型、权重、语料与参考实现资源**的许可、归属与
**交付形态**。启动器代码仍按根目录 `LICENSE`（GNU GPL v3，仅第 3 版）发布；
本文件不改动、也不扩大该代码许可证的范围。

依据用户 108 轮决定：模型直接放在仓库中，**单写一份许可证声明，与代码分开**。
因此以下资源按**独立汇集**处理：各资源保留各自许可、署名与限制，
**不与 GPL-3.0 代码合并为一个衍生作品**；非商业（NC）限制只及于相应
资源本身，不扩展到 GPL 代码；GPL 代码也不因本文件获得任何 NC 限制。
GNU/CC 兼容性口径：GPLv3 与 CC BY-NC-SA 4.0 不兼容，Creative Commons 对
GPLv3 的单向兼容只覆盖 BY-SA 4.0，不含 BY-NC-SA；仅独立汇集且各自保留
许可时可并存。**免费提供下载不等于用途必然非商业。**

来源说明：本仓库 `zip/` 下这些包由仓库所有者委托其他模型代工产出，
或基于公开上游模型/语料导出；各包自身的 README、model card、LICENSE
与署名保持原样，不以本文件覆盖。代工事实不改变上游资源的许可条件。

---

## 0. 109 轮交付形态拍板（本轮新增，覆盖 108 的"看着接入"口径）

| 包 | 形态 | 说明 |
| --- | --- | --- |
| `mc_mt_en_zh_v1` | **内置（built_in）** | 文件较小的那个，所有者自己找模型帮着训练出来的，打算做内置 |
| `mc-en-zh-onnx-int8-v5` | **预留端口（reserved_port）** | 预留好端口，但**不是内置** |
| `modmatch` | **可选安装（optional_install）** | 聚合搜索的选项，**不是内置**；用户没装时选项**灰色不可选但显示**，可手动安装 |
| `kcu-glm-upload` | **设计稿，不是真的有** | 让型号叫 `glm` 的那个模型写出来的；`glm` 是模型型号名，不是真实存在的项目 |
| `enderlink-bridge` | **EOS 嵌入** | EOS 嵌入即可；**保留 Epic Games 相关条款，不使用开源许可证** |

代码侧 `src/plugins/model_assets.rs` 用 `AssetMode` / `RepoPackage` 登记上述
形态；`model_options()` 保证聚合搜索选项**始终显示**，缺失时
`selectable=false`（灰）、`install_manually=true`；`model_install()` 只翻转
声明态，不复制文件、不启动运行时。

## 1. 逐包清单

| 包 | 路径 | 许可 | 署名 / 来源 | 109 形态 |
| --- | --- | --- | --- | --- |
| enderlink-bridge | `zip/enderlink-bridge/enderlink-bridge/` | 自带 `LICENSE` 为 MIT 全文（事实文件原样保留）；**EOS 相关部分按第 1.1 节，不使用开源许可证** | Copyright (c) 2026 EnderLink Bridge contributors | EOS 嵌入 |
| kcu-api-106-changes | `zip/kcu-api-106-changes/kcu-api-106/` | 随主仓 GPL-3.0 | 主仓增量补丁包 | 补丁待拍板 |
| kcu-glm-upload | `zip/kcu-glm-upload/glm/` | 见第 1.2 节，**不新增独立开源许可主体** | `glm` 为代工模型型号名 | 设计稿，不是真的有 |
| mc-en-zh-onnx-int8-v5 | `zip/mc-en-zh-onnx-int8-v5/onnx_int8/` | 见第 2 节 | 见第 2 节 | 预留端口，非内置 |
| mc_mt_en_zh_v1 | `zip/mc_mt_en_zh_v1/` | 见第 3 节 | 见第 3 节 | 内置 |
| modmatch | `zip/modmatch/modmatch/` | 见第 4 节 | 见第 4 节 | 聚合搜索可选安装 |

### 1.1 EOS 嵌入：保留 Epic 条款，不使用开源许可证

按用户 109 轮明确：**EOS 嵌入就行了，保留 epic games 相关的条款，不使用
开源许可证。** 具体：

- `enderlink-bridge` 内 `eos-sys` 预生成 FFI 与
  `bin/enderlink-bridge-linux-x86_64-eos` 属 EOS 相关部分，**不以 MIT /
  Apache-2.0 等开源许可证覆盖**，也不把 SDK 或其可分发代码当成开源组件
  再授权；`eos-sys` 包自身元数据若标 MIT/Apache-2.0，那只是其绑定包的
  事实元数据，不扩展到 EOS SDK。
- Epic 在线服务开发者协议 3.1 给予的是**不可再许可、可终止、非排他许可**，
  限于与视频游戏相关的应用整合，可分发代码仅以目标代码格式、作为视频游戏
  不可分割部分、向受 EULA 约束的最终用户分发；官方许可页亦写明 EOS 不适用
  于与电子游戏无关的应用。**这些条款原样保留，不被本文件、GPL-3.0 或 MIT
  替换、豁免或覆盖**；SDK 本体不在仓库内。
- `enderlink-bridge` 其余 Rust 代码自带的 MIT `LICENSE` 文件是仓库内既有
  事实文本，原样保留，但**不因该文件把 EOS SDK 纳入开源许可范围**。
- `-eos` 二进制在本项目中的适用性此前标为"未定性"；本轮按用户拍板改为
  **嵌入**，其权利边界仍以 Epic 条款为准，不使用开源许可证。

### 1.2 glm：设计稿，不是真的有

`zip/kcu-glm-upload/glm/` 的 README 内原文 `> 署名: GLM` / `> 许可: GPL-3.0`
是包内事实文本，**原样保留不覆盖**，但按用户 109 轮澄清：
**「glm 那个也不是真的有，是因为我让那个模型写的，那个模型的型号叫做 glm」**
——即该包是型号名为 `glm` 的代工模型写出的设计稿/参考实现，
**不是真实存在或已集成的第三方项目**，因此：

- 不登记为独立第三方许可主体，不新增"署名 GLM 的 GPL-3.0 项目"这一外部
  依赖；其文本署名只是代工产出的标记。
- 不把其中的 41 端点 REST、权限、自检、内核缓存等当作已存在的系统；
  仍按未合并设计稿处理，是否裁剪集成另行拍板。
- 其 README 建议在 `api::v1` 新增 3 个 `pub use`，**本文件不授权该改动**；
  `api::v1` 稳定面如需变更须另行拍板。

## 2. mc-en-zh-onnx-int8-v5（ONNX 英→中，**预留端口、非内置**）

`config.json` 自报 `MarianMTModel` / `marian` / `transformers_version 4.46.3`，
`tokenizer_config.json` 自报 `source_lang: eng` / `target_lang: zho` /
`MarianTokenizer`。**包内无 LICENSE、无 model card、无来源说明。**

联网核对到两种标注：Helsinki-NLP/Opus-MT 官方仓库写「We store public models
(CC-BY 4.0 License)」；而 HuggingFace 上 `Helsinki-NLP/opus-mt-en-zh` 的模型卡
被多处引用标为 `apache-2.0`，也有 en-zh ONNX 转换版标 `cc-by-4.0`。
标注并不一致，**按实际来源模型卡确认后再补写**：当前以原样保留处理，
不自行指定许可、不追加署名，也不宣称已获得某一许可。

109 形态：**只预留 `model.translate` 的接入端口**，不内置、不随启动器分发
权重、不默认绑定（代码里 `bind` 对它返回 `reserved_port_only`）。

## 3. mc_mt_en_zh_v1（MC 短文本英→中，**内置**）

`model_card.json` 自报：

- `data`: 205,760 训练对 / 30,688 验证对 / 2,476 来源；
  `source_note` = CFPA 汉化包 + 模组 jar 自带 lang + 原版 1.20.1
- `nmt`: 10.59M 参数，`chrF 2.13` / `BLEU4 2.33` / `exact_match 0.0`，
  `status = under-trained - 2 核 CPU 上限所致，需 GPU 续训`
- `tm`: 165,793 条翻译记忆（`tm.tsv.gz`），未见模组覆盖率 15.0%，命中准确率 98.0%
- **`license.corpus` = "CC BY-NC-SA 4.0 (CFPA) + 各模组自身 LICENSE"**
- **`license.advice` = "商用需自行确认/换自建语料"**

因此：

1. 语料与翻译记忆按 **CC BY-NC-SA 4.0**（署名-非商业性使用-相同方式共享
   4.0 国际）处理，署名指向 CFPAOrg/Minecraft-Mod-Language-Package；
   CFPA 官方与仓库 README 均确认其翻译内容采用该许可，项目自述开源、非盈利。
   模组 jar 自带 lang 另按各模组自身 LICENSE。
2. **NC 限制只及于该语料及其衍生内容，不扩展到本仓库 GPL 代码**；
   同时不把该语料合并成一个以 GPLv3 发布的衍生作品。
3. 商用分发前需：独立汇集并保留署名与许可、或换自建语料、或取得权利人
   明确授权。此项**未解决**，不因本文件视为已获授权。
4. `translator.rs` 是接进 Rust 的参考实现（建议 `ort` / `sentencepiece`），
   属代码部分，按本仓库 GPL-3.0；其建议依赖不在离线 vendor 内，未引入。

109 形态：**内置**（所有者自己找模型帮着训练出来的那个小文件）。内置是
交付形态拍板，**不等于已启动推理**：权重加载、ONNX 会话、SentencePiece、
翻译记忆查找仍是 `runtime_unstarted`，102 的 `pending_model` 回退不变。

## 4. modmatch（多平台模组聚合 / 排序，**聚合搜索选项、非内置**）

9 特征 + 9 权重 + 1 偏置的逻辑回归聚合器，权重文件约 930 字节，
推理零依赖；`README.md` / `OUTPUT.md` / `ROBUSTNESS.md` / `SECURITY.md` /
`STRESS_TEST.md` 与 `data/`、`train/` 同包。**包内无 LICENSE 文件、README
未声明许可。** 代码由所有者委托代工产出，按主仓 GPL-3.0 处理；
`data/` 下为 Modrinth / CurseForge API 结果与压测缓存，**再分发条款待核**，
未经确认不单独对外声称可自由再分发。模型权重随代码一并按 GPL-3.0。

109 形态：**不内置**，作为「聚合搜索」的一个选项。UI 口径：
**用户没有安装这个模型时，选项灰色不可选择，但是显示**；用户**可以手动安装**。
代码侧 `visible=true` / `selectable=false` / `install_manually=true`，
`model_install()` 翻转声明态；不复制文件、不启动排序宿主。

## 5. 接入状态（与许可分开）

108 轮新增、109 轮修订 `src/plugins/model_assets.rs`：登记三包资产到
`model.translate` / `model.rank` 两个槽位，并登记 `AssetMode`、
`RepoPackage`、灰色选项视图与手动安装。**只登记，不加载权重、不跑推理、
不编造译文或打分。** 真实 ONNX Runtime / SentencePiece / 排序宿主仍未启动；
102 的 `pending_model` 确定性回退不变；零新增 crate。

---

本声明随资源与代码的分开关系生效；任何合并、改许可、商用授权或
真实推理接线须另行拍板并留痕。
