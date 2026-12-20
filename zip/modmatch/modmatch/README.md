# modmatch —— 多平台模组聚合

一次查询，把 Modrinth、CurseForge、你自己的服务器（以及任意 HTTP JSON 接口）里的同一个
模组聚合成一张卡片。模型很小：**9 个特征 + 9 个权重 + 1 个偏置，权重文件 930 字节**，
可以直接打进启动器，推理零依赖。

## 证据分三级，越硬越先判

| 级别 | 判据 | 置信度 | 实现 |
|---|---|---|---|
| 1 | 两边有相同摘要（sha1 / sha512 / sha256 / md5） | 1.00，零误判 | `matcher.hash_match` |
| 2 | 别名表命中（缩写 `rpl`、旧名 `selene`、改名 `ait-forge`） | 1.00 | `matcher.alias_shortcut` |
| 2.5 | **冒名拦截**（名字只多了 official / port / 平台名，作者对不上） | 0.00 | `features.impersonation` |
| 3 | 身份键相同（slug 去掉 `-fabric/-forge/-neoforge/-quilt`） | 1.00 | 内置逻辑 |
| 4 | 9 个特征过逻辑回归 | 0..1 | `matcher.score` |

别名表在 `data/alias_map.json`，一组内的 `source:slug` 视为同一模组。这一层是确定性的，
放在特征预筛之前 —— 否则 `rpl` 与 `ritchies-projectile-library` 连共同词都没有，
会被预筛直接丢掉。

第三级只处理残余：**同一个模组但两边 slug 完全不同**。把 slug 从模型特征里拿掉是关键 ——
标签本身就来自 slug 共识，喂给模型它只会复读标签、把权重推到 3.15，然后对
`sodium-dynamic-lights` ✕ `dynamiclights-reforged`（同一个模组）判出 0.04。
降级成短路信号后，同一对升到 0.92 并正确合并。

## 合并是 N 路聚类，不是两两匹配

`matcher.aggregate_multi` 用并查集：任意两个来源、任意一对得分超过 `TH_SUSPECT` 就尝试合并，
**约束是每个簇里每个来源最多一条**（一个平台不可能给同一模组两条），冲突的边直接放弃。
簇的置信度取**最弱的那条边**，不会被一条强边把整簇抬虚。

实测（Modrinth + CurseForge + 本地清单三来源）：

```
查询 'sodium' ｜ Modrinth 5 条 ｜ CurseForge 5 条 ｜ KBS 本地清单 2 条 ｜ 合并后 6 条

 1 ● [已合并 1.00] 钠 · Sodium
      modrinth:sodium + curseforge:sodium + kbs:sodium
 2 ● [已合并 1.00] Sodium Extra（服务器定制版）
      modrinth:sodium-extra + curseforge:sodium-extra + kbs:sodium-extra
```

## 接更多平台（你的服务器）

数据源是可插拔注册表，四种内置类型，**新增平台不用改合并逻辑**：

1. **`json`** —— 任意 HTTP JSON 接口，用 `field_map` 描述字段位置，最省事
2. **`local`** —— 本地 `.json` / `.jsonl` / `.csv` 的 modlist（服务器直接导出）
3. **`modrinth`** / **`curseforge`** —— 官方 API

```bash
cp sources.example.json sources.json      # 改完自动生效
```

```json
{ "id": "kbs", "type": "json", "display": "KBS 服务器",
  "url": "https://your-server/api/mods?q={query}&limit={limit}",
  "items_path": "data",
  "headers": { "Authorization": "Bearer ..." },
  "field_map": { "pid": "id", "title": "name", "authors": "author",
                 "icon_url": "logo", "modid": "modid", "hashes": "hashes" } }
```

`field_map` 不写的键按同名取；`url` 里 `{query}` / `{limit}` 会被替换，没有占位符时自动加查询参数。
自定义协议就实现一个 `fetch(query, limit) -> list[ModItem]` 再 `register("kbs", MySource)`。
单个来源抛异常只在输出里打一行警告，不会拖垮整次搜索。

**建议你的服务器导出带 `hashes.sha1`** —— 有哈希就走第一级，零误判，模型都不用跑。

## 用法

```bash
export MODMATCH_CF_KEYFILE=/path/to/key.txt     # 或 MODMATCH_CF_KEY
python3 -m modmatch "sodium"
python3 -m modmatch "sodium" --sources modrinth,kbs      # 只启用两个来源
python3 -m modmatch "jei" --config ./sources.json --json
python3 -m modmatch "create" --no-icon                   # 跳过图标，最快
```

## 脏输入与旧格式兼容

见 `ROBUSTNESS.md`。两句话结论：

- 26 类脏输入（空值/零宽/组合符/20 万字符/注入串）× 200 条热门模组，**0 异常、0 误并**；
  代价是加了三条护栏——`lev_ratio` 长度上限 `MAX_DP=256`（原本 5000 字标题要 3.9 秒）、
  通用名封顶（`Mod✕Mods`、`Forge✕NeoForge` 曾能自动合并）、标题/简介截断。
- 旧结果靠 `modmatch/compat.py` 读：`detect → upgrade → check`，v1 幂等升级，
  认不出的主版本直接 `UnsupportedSchema`。**文本不能当接口**——v1 的正则在现在的文本上只能读到 0 条，
  这条有单测钉着。

## 装饰字符不影响识别

`🚀 Sodium ✨`、`(◕‿◕) Sodium`、`𝐒𝐨𝐝𝐢𝐮𝐦`、`ꜱᴏᴅɪᴜᴍ`、`Ѕоdium`、`S̸o̸d̸i̸u̸m̸` 都等于 `Sodium`：
`normalize.norm()` 走 NFKD → 删 `Cf` 零宽字符 → 小写 → 同形字母折叠 → 去组合符。
而 `Sodium 🔥` ✕ `Create 🔥` 仍然不相关 —— 装饰不会成为共同特征。
详见 `STRESS_TEST.md` 第六轮。

## 附加模组不是"疑似"

`Sodium` 与 `Sodium Extra`、`Create` 与 `Create: Copycats+`、`Xaero's Minimap` 与 `Xaero's World Map`
—— 模型会给 0.6~0.95，但它们是**两个模组**，标成"疑似同一模组"就是把用户往错的方向推。

`features.relation()` 在标题结构层判定 `same / addon / sibling`：`addon` 与 `sibling` 一律不合并、
不标疑似、各自单平台，同时互相挂 `related`（"所属本体 / 附加模组 / 同系列模组"）供 UI 展示。
改名有专门放行条件（同作者 + 标题≥0.80 + 简介≥0.80）。详见 `STRESS_TEST.md` 第四轮。

## 输出格式

`OUTPUT.md` 是完整字段说明。一句话：`schema: "modmatch.result/1"`，`entries[].status`
只有 `merged` / `suspect` / `single`，`offers` 统一到"能下的来源"（单来源也有，长度 1），
`evidence` 自带中文 `label`。三种渲染：`--format text|md|json`。

## 压力测试（25 万组配对）

两平台各取 100 条做全配对，再加 5 个主题 × 各 100+100，共 **260,000 组配对**：

| 场景 | 合并 | 漏配 | 错并 | 预热耗时 |
|---|---|---|---|---|
| 热门榜 100×100 | 42（+2 条仅模型可判定） | 0 | 0 | 0.23s |
| 5 主题 500×500 | 121 | 0 | 0 自动 / 4 降级疑似 | 0.30~1.48s |

细节见 `STRESS_TEST.md`。测出的主要问题是 add-on 被并进本体，已加护栏：
模型判定的簇需 `score≥0.92 且 title_sim≥0.80` 才能自动合并，否则降级 `suspect`。

性能从 76s 优化到 0.23s：每条只建一次 profile，配对前先过零成本预筛。

## 训练结果（1077 条样本，按查询词分组切分）

```
训练集: acc=0.959  precision=0.714  recall=0.946  f1=0.814  auc=0.986
验证集: acc=0.970  precision=0.783  recall=0.818  f1=0.800  auc=0.991
```

第二轮补了两类难负样本（`train/build_hard_neg.py` 从压测缓存里挖）：
1. **同作者不同模组** —— Xaero's Minimap ✕ Xaero's World Map 这类，102 条
2. **add-on 与本体** —— 一个标题包含另一个且长度差 ≥ 8，106 条

它们把 `xaeros-minimap ✕ xaeros-world-map` 从 0.818 压到 0.717（仍会进 `suspect`，
但不会自动合并）。

特征与权重（标准化后）：

| 特征 | 含义 | 权重 | 成本 |
|---|---|---|---|
| title_sim | 标题词集合 Jaccard 与编辑距离取大 | +1.430 | 0 |
| icon_sim | 图标 dHash 汉明相似度 | +0.626 | 1 次图片请求（有缓存） |
| author_sim | 作者署名交集 | +0.626 | 0 |
| loader_sim | 支持加载器 Jaccard | -0.598 | 0 |
| desc_sim | 简介字符 3-gram 余弦 | +0.567 | 0 |
| mcver_sim | 支持 MC 版本（只比主次版本） | +0.413 | 0 |
| dl_sim | 下载量对数比值相似度 | +0.353 | 0 |
| cat_sim | 非噪声类别 Jaccard | 0 | 0 |
| modid_sim | jar 内 modid 是否一致 | 0 | 需解析 jar |

`cat_sim` / `modid_sim` 权重为 0：前者在候选集内没区分度，后者搜索阶段拿不到 jar。
`loader_sim` 为负是数据集里正负样例的加载器分布接近造成的噪声，权重小、影响有限。

## 训练流程

```bash
python3 train/build_dataset.py   # 采集 + 造样本（结果缓存在 data/raw_searches.json）
python3 train/train.py           # 产出 train/weights.json
```

标签是弱监督的：保留每个搜索词的完整结果列表，在**同一搜索词内部** MR×CF 两两交叉 ——
搜 `sodium` 时 CurseForge 同时返回 Sodium、Sodium Extra、Sodium Options API，
这些"同级同族"才是线上真正会进模型的难负样本。早期版本用"一模组一条"的池子，
随机交叉对全被阻塞分挡掉，指标虚高到 1.000，毫无参考价值。

## 名字怎么切：连字符不是装饰

slug 里的 `-` / `_` / `.` / 驼峰都是**结构分隔符**，不是可以随手抹掉的噪声：

```
create-steam-n-rails  →  create | steam | n | rails
CreateSteamNRails     →  create | steam | nrails
Create: Steam 'n' Rails → create | steam | n | rails
```

三种写法 `identity_key` 相同（去尾部加载器词后拼接）→ 直接 1.00 合并，这是"同项目的写法变体"。
切出来的词元还与对方标题交叉比对，一侧标题只有副标题时（`Steam 'n' Rails`）能把分数救回来。

但 `create-steam-n-rails` **不等于** `create` —— 前者是基座 + 副标题，属于附加模组，由 `relation()` 挡住。
连字符切开的不同个数，恰好就是"基座 / 子模组 / 分装"的区别，这里不能图省事当同义词。

## 有人是恶意的

真实平台上存在把别人的模组名复刻一遍、加个 `official` / `port` / 平台名的包。
判定条件（`features.impersonation`）：

1. 作者对不上（`author_sim == 0`，账号改名这种包含关系已按 0.7 放过）；
2. 身份键不相同（完全相同是另一档"抢注同名"，照样合并但会在 companion 报备）；
3. 一侧的词集**严格包含**另一侧，且差异词全部落在"权威 / 搬运 / 平台名"词表里
   （`official` `real` `original` `port` `fork` `reupload` `crack` `better` `pro` `curseforge` `mc` …）。

命中就 0.00 —— 不合并、不标"疑似"，只在两端挂 `lookalike`，启动器显示"疑似冒名，请勿混用"。
200 条热门真实数据上两两交叉，命中 0 例，没有误报把正常条目染红。

## 性能

- 配对走倒排索引（词 / 身份键 / slug 前 3 字符 / 作者 / 哈希 / 别名），候选率约 4.6%，
  与全量两两**逐对等价**（`tests/test_index.py` 用暴力路径比对）；
- 编辑距离先用字符多重集上界剪枝，再走带状 DP，结果与精确值一致；
- 图标并发预取（默认 16 线程，`MODMATCH_ICON_WORKERS` 可调），冷启动 196 张 113s → 23s；
- 候选对超上限改成截断 + 日志，不再整个查询失败。

## 污染体检

```bash
python3 tests/contamination_audit.py            # 评估泄漏 / 数据冗余 / 别名表 / 攻击回放
python3 tests/contamination_audit.py --network  # 额外抽样复算图标缓存
```

结果里的 `offers[].raw` 是平台原文（净化 + 4KB 上限，不参与判定），
`entries[].decided_by` 说明这条是靠哈希、标识还是模型并起来的。

## 安全

平台字段一律当敌意输入处理：双向控制符/零宽字符/HTML 直接剥掉，
URL 只放行 https + 平台域名，请求限制大小与重定向目标，
图片限制像素与帧数，配对限制规模，权重与别名表带摘要校验。
详见 `SECURITY.md`（含"明确不做什么"）。

```bash
python3 -m modmatch --verify     # 权重/别名表完整性与摘要
python3 -m modmatch --check out.json   # 结果文件不变量（启动器读之前跑）
```

## 已知限制

- 弱监督标签只覆盖知名模组，中文译名、小众/移植版代表不足；权重只当排序先验，阈值是安全网
- 作者改名、搬运/重制版仍需映射表兜底（哈希能覆盖的那部分不需要）
- 冒名闸门只认"词集严格包含 + 差异全是官方/搬运词"这一种形态：
  `sodium` ✕ `sodium-official`、`create` ✕ `create-fabric-port` 会被拦下并标红，
  但把名字改一个字母（`sodlum`）或整体重写的不在此列 —— 那属于"不同模组"，本来就不会合并
- 图标会被 CDN 重编码，dHash 容忍压缩缩放，容忍不了换图和撞图（通用图标、AI 图）
- **动图图标按不可用处理**：最多采 3 帧，帧间相似度 < 0.90 判为 `unstable-anim`
  直接返回未知（0.5），不给假证据；帧间几乎不变（如轻微闪烁）则取首帧正常用
- CurseForge `hashes` 可能为空，`fileFingerprint` 是它自己的指纹，不能和 SHA1 直接比
- CurseForge 的 `modLoader` 是数字枚举（4=Fabric、6=NeoForge），按名字解析会直接丢 Fabric

## 接进启动器

`train/weights.json` 就是全部模型。Kotlin 侧按同样 9 个特征顺序算一遍
`sigmoid(sum(w*(x-mean)/std)+b)` 即可。`matcher.score` 会校验维度，
权重文件和代码版本对不上直接报错，不会静默算错。

## 文件

```
modmatch/
  modmatch/sources.py    数据源注册表：modrinth / curseforge / json / local
  modmatch/matcher.py    证据分级、N 路并查集聚类
  modmatch/features.py   9 个特征 + 阻塞分
  modmatch/normalize.py  归一化、编辑距离、n-gram 余弦、身份键
  modmatch/icons.py      图标 dHash（只缓存哈希，不缓存原图；动图不可用则返回未知）
  modmatch/cli.py        命令行
  sources.example.json   多来源配置样例
  data/kbs_modlist.json  本地清单样例（演示第三来源）
  data/pairs.jsonl       训练样本
  train/                 造样本、训练、weights.json
  tests/                 20 个离线单测（不联网、不需要密钥）
```


## 项目类型（`--type`）

同一个聚合器现在管的不只是模组。平台侧的类型映射：

| `--type` | Modrinth | CurseForge classId | 说明 |
|---|---|---|---|
| `mod`（默认） | mod | 6 | 模组 |
| `modpack` | modpack | 4471 | 整合包 |
| `resourcepack` | resourcepack | 12 | 材质包 |
| `shader` | shader | 6552 | 光影包 |
| `world` | —（该平台没有） | 17 | 世界存档，只能单平台或跨自建源 |
| `datapack` | datapack | 6945 | 数据包 |
| `plugin` | plugin | 6945 | 服务端插件 |

```bash
python3 -m modmatch "faithful" --type resourcepack
python3 -m modmatch "complementary" --type shader
```

# 文件指纹（`--file-check`，默认开，**不下载任何文件**）

下载页用的就是这一档：用户还没点下载，不能为了判断去拉几十 MB。
两个平台的 files 接口本来就带 sha1：

- CurseForge `/v1/mods/{id}/files` → `fileName` / `fileLength` / `hashes[SHA1=algo 1]`
- Modrinth `/v2/project/{id}/version` → `files[].filename` / `size` / `hashes.sha1`

三档结论：

| 证据 | 分数 | 含义 |
|---|---|---|
| sha1 有交集 | 1.00（`decided_by=file`） | 两个平台各自上传了**同一个文件** |
| 归一文件名 + 字节数都相同 | 0.96 | 同一个构建，几乎必然是同一件 |
| 同名但大小/哈希不同 | 不改分（记 `file_mismatch`） | 各平台各自编译，属常态，不能据此否定 |

一次查询最多核 8 对（每对两次 JSON、几 KB），`--no-file-check` 可关。

# 增量：算过的对不再算（默认开）

```bash
python3 -m modmatch "sodium" --limit 12        # 第二次跑：1.9 s，2 个请求
python3 -m modmatch "sodium" --no-pair-cache   # 调试/复现时关掉
```

缓存键是**内容指纹**（标题/slug/作者/简介/modid/哈希/图标），不是 id——改名换图的项目
会自动重算。换权重或改特征，整个库自动失效。下载量不进指纹，改成命中时复核比值
（漂移 >10% 才重算），否则每天都会全量重算一遍。

实测：同参复跑 27.5 s → 1.9 s，HTTP 22 → 2；把 limit 从 8 拉到 12，旧对全部复用。

# 下载页 vs 搜索页（`--page`）

```bash
python3 -m modmatch "iris" --page download    # 只核 2 对、命中即停、不开 deep
python3 -m modmatch "iris" --page search      # 默认：核 8 对，把整页并干净
```

下载页要答的只有"这条是不是对面那条"，多核一对只是多花请求；被跳过的对会带
`file_unchecked: true`，表示"没核过，而不是核过只有模型分"。

`--stats` 打出这次查询的接口次数与流量：

```
· 本次查询：HTTP 4 次（重试 0），下行 95.7 KB（解压后 632.6 KB）
```

请求全部走 gzip（下行约为原文的 1/6.7），`Content-Length` 与解压后体积分别设闸。

# 深验证（`--deep`，只给离线巡检用）

**下载页不要开**：它会下载文件。用途是离线抽检/后台巡检时把
"平台声明的哈希都没有、但很可能就是同一件"的对定案。

默认只用接口字段判定。`--deep` 会为"差一点定案"的对**下载模组文件**，读
`fabric.mod.json` / `mods.toml` 里的 `modid`：

- 两侧 modid 有交集 → 直接 1.00（`decided_by=modid`，文案"jar 内 modid 一致"）
- modid 不同 → 直接 0.00
- 拿不到（作者关闭了 CurseForge API 分发）→ 维持原判，不猜

代价：一次搜索最多 24 对、8 并发、缓存 7 天。

**不下载整个包**：读取走 HTTP Range，只取 zip 尾部的中央目录和那一个元数据条目。
1.2MB 的模组读 60KB 左右，18MB 的 Create 读 1.35MB（中央目录本身就有 1.2 万条记录）。
`edge.forgecdn.net` 对 Range 回 404，会自动跟随它的 302 到 `mediafilez` 再读；
任何一步不对（断流、被截断、ZIP64）就退回整包下载，不猜。

jar 的下载上限是 40MB（`MAX_JAR_BYTES`），**不能沿用图片的 8MB 预算**——
之前就是这条把 Create 这种 19MB 的包整批挡在门外，还报成"所有下载源都失败"。


## 下载源聚合（`MODMATCH_MIRRORS`）

下载 jar 时按链试多个源，记下 `via` 与每个源的 `attempts`：

```
MODMATCH_MIRRORS="cf-api,cf-api-post,bmclapi,custom:https://mirror.example.com/files/{path}/{fileName}"
```

- `cf-api` / `cf-api-post`：CurseForge 官方（静态地址 / 临时地址，后者是 POST）
- `mr-api`：Modrinth 官方 CDN
- `bmclapi`：BMCLAPI 路径模板。**官方文档不含 CurseForge 接口，实测 404**，
  探一次即标记 unsupported 并缓存 24 小时（留作将来支持时的开关）
- `custom:`：自建镜像，占位符 `{fileId}` `{path}` `{fileName}` `{modId}`，只接受 https

默认只开官方两条。
