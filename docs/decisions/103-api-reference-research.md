# 103 登记：插件 API 先查再定（参考调研 + 草案骨架）

用户的本轮方法论反馈：插件设计里 API 拿不准时，去看别人的仓库或直接联网
搜索，不要凭空拍。本轮据此执行：先联网调研，再落一份可编译的草案数据层，
**不改 102 运行时行为、不加载 dll、不调用 init、不接真模型**。

## 2. 时间戳与范围

承接 102 工作段。新增 `src/plugins/manifest.rs`（纯解析 / 校验）、
CLI 三条草案命令、`scripts/plugin_manifest_guard.py`、本文件与公仓两份文档。
`api::v1`、101 注册表、102 九个模块的行为、LICENSE、演示页、Cargo.toml、vendor 全未动。

## 3. 调研矩阵（两轮 web_search + 原文精读）

| 参考项目 / 文档 | 查到的做法 | 我们草案的对应点 |
| --- | --- | --- |
| Extism 官方 Manifest、JS/.NET SDK | `wasm[]`(path/data/url) + `memory.max_pages/max_http_response_bytes/max_var_bytes` + `allowed_hosts/allowed_paths/config/timeout_ms`；白名单为空即全禁 | `limits` 白名单 + 有界值；`config` 自由 map 但键受校验 |
| VS Code 官方扩展清单 | `contributes` / `activationEvents` / `engines.vscode` / `extensionDependencies` / `capabilities`；`onCommand:...` 懒激活 | `contributes[]` + `activationEvents[]` + `dependsOn[]` + `apiVersion` |
| Hypaware LLP 0005 / Authoring | 声明式 contributes 与命令式 register 并存；manifest 是 fast path、activate 是 fallback；命令的 name/summary 必须与注册一致 | 102 的 `expose` 保持，manifest 只作可选声明层，不替换 |
| Arcade plugin model | `plugin.json` 带 `schemaVersion` / `toolManifest` / `componentSha256`；`apiVersion` 是字符串必须等于 `"1"`；WIT 包 `arcade:tool@1.0.0`；**声明权限 ≠ 授权**，每次调用复查，禁止静默提权 | `schemaVersion`/`apiVersion` 字符串；`componentSha256`；`capabilities` ⊆ 白名单、`grants` ⊆ `capabilities` |
| wasmnest validation / api_registry | id 反向域名、目录名必须 = manifest id；「注册即声明，未声明不可调」；owner_of 单锁内返回；抢占 fail-closed | `valid_reverse_domain_id` + `dirBinding == id`；沿用 102 的 probe/expose 语义 |
| abi_stable prefix_types / library_evolution | `#[sabi(last_prefix_field)]`，新字段只能加末尾，缺失字段 getter 返回 Option，对齐 ≥ usize 且不可变 | `struct_size` 世代判断；v1/v2 只按追加字段区分 |
| 真实 Win32 DLL 插件仓库 / x64dbg / Ark / cbSize 惯例 | `GetDescriptor(uint32_t host_abi)` 不支持的版本返回空；描述符含 struct size + ABI + 唯一 id + init/shutdown；逆序关闭；不跨 DLL 传 STL/异常；`cbSize >= FIELD_OFFSET(...) + sizeof(...)` 判断世代 | `AbiDescriptor` + `negotiate(host_abi, d)`；`struct_size < V1` 直接拒绝 |
| ek-core / wasmnest bus | `deps()` 仅作排序提示、服务目录自报、`services()` 现场取；私有 topic `::` 按属主定向投递 | 102 的 `depends_on`/`ready`/bus 定向保持不变 |
| DeepL / LibreTranslate 翻译 API | `text[]`(或 `q[]`) + `source_lang`/`source`(可 auto) + `target_lang`/`target` + `format` + `alternatives` + `context`；响应按请求顺序返回 `translations[]`/`translatedText` + `detectedLanguage` | `TranslateRequest` 字段与顺序保持；pending 时 `text: null` |
| Cohere Rerank v2 / Vercel AI Gateway | `model/query/documents[]/top_n/max_tokens_per_doc`；`results` 按重排顺序，`index` 指向**提交时**的 documents 下标而非新名次；`relevance_score` | `RankRequest` + `pending_rank` 的 `index_semantics=submitted_document_index`；pending 时分数为 null |
| VS Code LanguageModelChat / Hypaware LLP 0009 | `justification/modelOptions` 流式响应；核心拥有 dispatch、插件只注册命令、禁止互相注入选项 | 102 CLI 与模型槽位保持核心分发，草案层不注入 |

原文精读：Extism 官方 Manifest 概念页、VS Code 官方 extension-manifest、
abi_stable 0.10 prefix_types、LibreTranslate translate 接口页；其余为检索摘要
与 docs.rs / GitHub 仓库文档。Cohere 官方页两次抓取被安全策略挡下，改用其
v2 文档检索摘要 + Vercel AI Gateway 的 `rerank()` 调用示例交叉核对，未冒充
已读官方原文。

## 4. 六类 API 的草案（Rust 签名 + 来源）

```rust
// A. 包清单：Extism / VS Code / Arcade / wasmnest
pub fn parse_manifest(raw: &str) -> Result<PluginManifest, ManifestReject>;
// B. 声明式贡献点，不替换 102 命令式 expose：Hypaware 0005
pub struct Contribution { pub kind: String, pub name: String, pub summary: String }
// C. 原生 ABI 协商：GetDescriptor(host_abi) + cbSize + abi_stable prefix
pub fn negotiate(host_abi: u32, d: &AbiDescriptor) -> Negotiation;
// D. 能力声明与授权分离：Arcade + Extism
//    capabilities ⊆ ALLOWED_CAPABILITIES, grants ⊆ capabilities
// E. 翻译模型契约：DeepL / LibreTranslate
pub fn parse_translate_request(v: &Value) -> Result<TranslateRequest, ContractReject>;
pub fn pending_translate(req: &TranslateRequest) -> Value;
// F. 排序模型契约：Cohere Rerank v2
pub fn parse_rank_request(v: &Value) -> Result<RankRequest, ContractReject>;
pub fn pending_rank(req: &RankRequest) -> Value;
```

CLI 草案验证入口（102 的 20 条命令一个没删，新增 3 条）：

```
kcu_pluginctl manifest validate '<plugin.json>'
kcu_pluginctl manifest fields
kcu_pluginctl abi negotiate '<descriptor.json>'
kcu_pluginctl contract translate '{"text":["hello"],"target_locale":"zh-CN"}'
kcu_pluginctl contract rank '{"query":"q","documents":[{"id":"a","score":1},{"id":"b","score":9}],"top_n":2}'
```

## 5. 与 102 的兼容映射（草案，未接线）

| 草案 | 真接线时应委托给 | 现在 |
| --- | --- | --- |
| `pending_translate` | `models::fallback_translate` + `TranslatePhase` | 独立返回 `text:null` |
| `pending_rank` | `models::fallback_rank` + `disperse_suspects` | 独立按 score 降序 / id 升序 |
| `capabilities`/`grants` | `HostBridge::grant` + 每次 `call` 复查 | 只做静态子集校验 |
| `contributes` | `ApiRegistry::register` / CLI dispatch | 只做声明校验，不注册 |
| `AbiDescriptor` | `libloading` + `kcu_plugin_init` | 只做 cbSize / abi_version 协商，**不加载** |

## 6. 明确没定 / 需拍板（不冒充已定）

- `entry: "native" | "wasm"` 二选一未定；Extism/WIT 路线与 Win32 DLL 路线
  的取舍仍是 102 遗留问题。
- `init_symbol = "kcu_plugin_init"` 只是描述符里的字符串，宿主**仍未调用**。
- `ABI_STRUCT_SIZE_V1 = 48` / `V2 = 64` 是占位数字，真正定 ABI 前要按
  `#[repr(C)]` 实际布局算，并固定 packing。
- 清单字段目前全部必填；是否把 `activationEvents`/`limits`/`config` 改为可选
  默认值，等包格式冻结前再定（Hypaware 0005 强调包格式冻结后难改）。
- 模型请求的 `alternatives`/`max_tokens_per_doc` 上限按外部 API 惯例暂定，
  真模型接入时按实际模型能力改。
- 签名 / 作者认证 / 撤销 / 回滚未做（Arcade 也列为 future work）。

## 9. 自我批判

这轮先查后定，但仍有边界：Cohere 官方页抓取失败，用检索摘要 + 第三方
调用示例交叉核对，未读到官方原文；Extism 仓库 `manifest.rs` 的 raw 链接
也抓取失败，改用官方概念页与 SDK 文档。两处都已在上面标注，**没有把
「搜到摘要」写成「读过源码」**。草案里的 48/64 字节是占位，不是真实布局，
已写明。首次接线曾把 `doc.<i>` 默认 id 写成 `Box::leak`，改回普通
`format!`；E417 留痕。

## 10. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 946 lib 单测全绿、45 守卫、CLI 三命令实跑、纯数据层零加载、零新增 crate、两仓文档齐备 |
| 已失败 | E417 一处实现瑕疵（`Box::leak`），已修；两次原文抓取失败已标注降级来源 |
| 未证实 | 真实 dll 加载、MSVC/Win7、WIT/Extism 可用性、48/64 布局、包格式冻结 |
| 未启动 | init 调用、dlsym 桥接、清单接线到运行时、真模型接入、签名注册表 |
