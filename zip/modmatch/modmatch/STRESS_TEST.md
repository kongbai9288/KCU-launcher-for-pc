# 压力测试报告（2025-12-05）

两轮验证，全部可复算：`python3 tests/stress_100x100.py`、`python3 tests/stress_multi.py`。
缓存原始数据在 `data/stress_100.json` 和 `data/stress_multi.json`，不依赖密钥也能复跑审计。

## 第一轮：两平台各取 100 条（热门榜）

取数：Modrinth `/search?limit=100&index=downloads` 单次请求拿满 100；
CurseForge `pageSize=50` 翻两页拼 100。

| 指标 | 结果 |
|---|---|
| 候选池 | 100 × 100 = **10,000 组配对** |
| 合并簇 | 158（多来源 42 / 单来源 116） |
| 合并对 | 42，其中 slug 判定 40、**模型判定 2** |
| 可判定召回 | 40/40 = **100%** |
| 逐条人工核验 | 42/42 **全部正确** |
| 未合并侧最高分 | 0.051（远低于 0.55 阈值，无漏配） |
| 预热耗时 | **0.23s** |

两条只有模型能救回的硬别名：

```
[0.99] Bookshelf        : bookshelf-lib  ✕ bookshelf
[0.98] Moonlight Lib    : moonlight      ✕ selene        ← CF 侧老 slug
```

## 第二轮：5 个主题 × 各 100+100

主题：optimization / library / adventure / technology / storage。
合计 **500×500 = 250,000 组配对**。

| 主题 | 合并 | 模型判定 | 降级为"疑似" | 未合并侧峰值 | 冷启动 s | 预热 s |
|---|---|---|---|---|---|---|
| optimization | 36 | 5 | 3 | 0.317 | 94.65 | 0.51 |
| library | 6 | 1 | 0 | 0.070 | 38.07 | 0.40 |
| adventure | 15 | 4 | 0 | 0.394 | 98.27 | 0.75 |
| technology | 36 | 4 | 1 | 0.241 | 71.20 | 0.30 |
| storage | 28 | 1 | 0 | 0.275 | 142.32 | 1.48 |
| **合计** | **121** | **15** | **4** | ≤0.394 | — | 0.30~1.48 |

- 15 对模型判定逐条核验：13 对正确（FoamFix、Tritium、RPMTW Platform、Ritchie's Projectile
  Library、Wormhole、Magitech、Wan's Storage Shelves 等，两边 slug 完全不同）
- 4 对被降级为 `suspect`，需用户确认后才算合并
- 未合并侧最高分 0.394（"Wild Adventure" ✕ "Varied Adventure"，确是不同模组），**无漏配**
- 冷/热差异全部来自图标下载：每轮新增 100~200 张图，匹配本身只要 0.3~1.5s

## 测出来的三个问题（已修）

**1. 有 add-on 被并进本体**
`AnvilCraft` ✕ `AnvilCraft: Gravity Technology` 一度被判 1.00 自动合并。根因是"模型判定的簇
也能直接进 auto"，而 add-on 与本体在标题包含关系、作者、图标、加载器上都高度相似。
修法：模型判定的簇只有在 `score≥0.92 且 title_sim≥0.80` 时才允许 auto，否则降级 `suspect`。
同一处另一个例子（`HBM Hamster Reloaded` 0.65、`Substrate` 0.90）也一并被降级。

> 注：`AnvilCraft` 那一对现在仍是 auto，但原因是两边 **slug 都是 `anvilcraft`** ——
> 属于平台用同一 slug 承载改名条目的数据现象，身份键一致时合并是可辩护的。

**2. 性能：76s → 0.23s**
初版每对都重新归一化标题、重建描述 3-gram，10,000 对要 76 秒。改成每条只建一次 profile
（归一化结果、词集合、3-gram 集合、作者/加载器/版本集合全部预计算）+ 零成本预筛
（标题无共同词、slug 无共同前缀、作者不重叠就直接丢弃）后降到 0.23 秒，结果完全一致。

**3. 图标是唯一真实瓶颈**
10,000 对里只有 71~137 对通过预筛进入打分，图标请求本来就不多；但冷启动时每张图
0.2~0.5s，一轮 100~200 张就把耗时拉到 40~140s。启动器里应该：图标异步加载、
dHash 落盘缓存（已实现）、首屏不等图标。

## 结论

- 热路径延迟 0.3~1.5s / 万级配对，可以放进启动器的搜索流程
- 在 25 万组配对里没有发现"该合没合"的漏配，错并风险集中在 add-on 场景，已用护栏降级
- 剩下的 4 条 `suspect` 是目前唯一需要人确认的部分，正合适放在 UI 上做成"疑似同一模组"

## 已知未覆盖

- 中文译名、作者改名、搬运版没有进入这批数据（两平台热门榜以英文名为主）
- CurseForge 侧 `hashes` 为空，哈希级配对只在本地清单样例上验证过
- 五轮都只取 top100，尾部冷门模组（下载量 < 1 万）未采样

---

# 第三轮：硬对评估（别名 / 改名 / add-on）

前两轮测的是"数据量"，这一轮测"难例"：人工核验 21 对，正 11 / 负 10。
评估脚本 `python3 tests/eval_gold.py [--model-only]`，条目按 slug 现取并缓存。

| 口径 | 精确率 | 召回 | 误并 |
|---|---|---|---|
| 纯模型（不用别名表） | 0.917 (11/12) | 1.000 (11/11) | 1（`xaeros-minimap ✕ xaeros-world-map` 0.717，仅 `suspect`） |
| 全链路（含别名表） | 0.917 (11/12) | 1.000 (11/11) | 同上 |

正例覆盖：`bookshelf-lib↔bookshelf`、`moonlight↔selene`、`optitritium↔tritium`、
`createefficientgauge↔createefficientvisuals`、`rpl↔ritchies-projectile-library`、
`ait-forge↔adventures-in-time-forge`、`wormhole↔wormhole-portals`、
`magitech_mod↔magitech-arcane-engineering`、`wans-storage-shelves↔storage-shelves`、
`sodium-dynamic-lights↔dynamiclights-reforged`、`tensura_beyond_adventures↔beyond-adventures`。

## 必须记下的一次自我纠错

第一版评估里 `rpl`、`ait-forge`、`wormhole` 三对判分为 0.002~0.021，我一度写进报告说
"缩写别名模型救不回来、必须靠别名表"。复核后发现是**我自己把 gold 集里 MR 与 CF 的 slug 写反了**，
取到的是 `ArmorPlus`、`LeapOfFaith`、`Map Wormhole` 三个不相干的模组。
修正后同样三对模型判分是 0.988 / 0.978 / 0.978 —— 本来就该合并。

结论修正：**这批难例模型自己就能覆盖，别名表不是必需品，而是"标题完全不同"时的确定性兜底**
（例如 `sodium-dynamic-lights` ✕ `Sodium/Embeddium Dynamic Lights`，模型只给 0.830，
落在 `suspect` 需要人确认）。这也说明评估集本身必须先核一遍，否则会得出完全错误的结论。

## 目前唯一还站得住的短板

`xaeros-minimap ✕ xaeros-world-map`：同作者、同图标风格、同加载器、标题共享 `xaeros` 词。
模型给 0.717，进 `suspect` 而不是 `auto`。已通过 102 条同作者负样本把它从 0.818 压到 0.717，
但仍高于 0.55 阈值 —— 这类"同作者兄弟模组"目前必须让用户在 UI 上点一下拆分。

---

# 第四轮：附加模组 / 同系列闸门（修"用户会被撅死"的那类错）

## 问题

模型只看"像不像"，看不出**是不是两个不同的模组**。实测热门榜里有一大批这种对：

| 配对 | 模型分 | 真相 |
|---|---|---|
| `Create: Copycats+` ✕ `Create: Connected` | 0.615 | 两个不同作者做的 Create 附属模组 |
| `Xaero's Minimap` ✕ `Xaero's World Map` | 0.717 | 同作者的兄弟模组，不同功能 |
| `Refined Storage - JEI Integration` ✕ `Refined Storage - Curios Integration` | 0.897 | 同系列两个集成模组 |
| `Refined Storage - EMI Integration` ✕ `Refined Storage - Mekanism Integration` | 0.952 | 同上 |
| `Sodium` ✕ `Sodium Extra` | 0.042 | 附加模组 |

它们全在 0.55 以上，也就是会被标成「疑似同一模组」。这正是用户说的那句话：
**附加模组不是"待确认的同一物"，是"两个不同的模组"**，标成疑似等于把用户往错的方向推。

## 做法：标题结构层的关系判定（`features.relation`）

不看相似度，看标题的构成关系：

| 类型 | 判据 | 例 |
|---|---|---|
| `same` | 去掉平台标记（fabric/forge/neoforge/版本号/`[Neo/Forge]`）后词集一致；或差异词正好是首字母缩写 | `Sodium` / `Sodium (Fabric)`、`Just Enough Items (JEI)` / `Just Enough Items` |
| `addon` | 一个是另一个 + 附加标记（plus/extra/additions/addon/integration/compat/tweaks/reloaded/refabricated/...），或副标题结构 `基座: 副标题` | `Sodium` / `Sodium Extra`、`Create` / `Create: Steam 'n' Rails` |
| `sibling` | 共享**有身份**的词，两侧差异词互不相像 | `Xaero's Minimap` / `Xaero's World Map` |

`addon` 与 `sibling` 一律：**不合并、不标疑似、各自单平台**，同时在结果里互相挂 `related`，
前端显示成「所属本体 Create」「附加模组 Create: Copycats+」「同系列模组 …」。

三个必须处理的坑：

1. **`+` 与 `Plus` 是同义词**：`Create: Copycats+` 与 `Create: Copycats Plus` 是同一个模组，
   不做等价会把它们判成附加关系。归一化时先把 `+` 读成 `plus`。
2. **`1.8.+` 不是 plus**：`Ender Storage 1.8.+` 曾被判成 `Ender Storage` 的附加模组。
   版本后缀（`1.8.+` / `1.20.1+`）必须先整段剔掉，再处理 `+`。
3. **只共享 `core` / `api` / `library` 不算兄弟**：`Particle Core` ✕ `Sodium Core Shader Support`
   共享 `core`，但它们毫无关系。共享词里至少要有一个不在通用词表里的词。

## 护栏：改名不能被误杀

`Create Efficient Gauge` → `Create Efficient Visuals` 是同一个模组的改名，结构上却是 `sibling`。
唯一放行条件：**同作者 + 标题相似 ≥0.80 + 简介相似 ≥0.80**，这时交回模型判（判并）。

## 结果

| 口径 | 之前 | 现在 |
|---|---|---|
| 硬对集精确率 | 0.917 (11/12) | **1.000 (11/11)** |
| 硬对集召回 | 1.000 (11/11) | 1.000 (11/11) |
| 硬对集负例误并 | 1（Xaero 0.717） | **0** |
| 100×100 热门榜合并 | 42 对 | 42 对（一条不少） |
| 5 主题 25 万组配对合并 | 118 对 | 118 对（一条不少） |
| 5 主题"疑似错并" | 1（`Substrate` 0.90） | **0**（`Sodium Add-on: Substrate` 现在 0.45，归入单平台） |

顺带修掉一个上一轮引入的回归：**`Fabric API` ✕ `Fabric API` 被通用名封顶压到 0.54**。
身份键相同是确定性证据，不该套通用名封顶 —— 现在 slug 层不再封顶，模型层才封顶。

## 评估口径统一

`eval_gold.py` 原来自己写了一套阈值逻辑，和线上不一致（所以线上已挡下的对，在评估里还显示 0.717）。
现在两侧共用 `matcher._judge_pair`：`match_pairs` 走批量路径，`decide()` 给评估与"为什么没合并"用，
同一份分级顺序，不会再有第二套口径。

测试：`tests/test_addon.py`（13 个），覆盖 same/addon/sibling/中性 + 全链路 + 输出 + 改名放行。

---

# 第五轮：同作者的两个方向 + companion.json

## 一、同作者同名 → 抬分（不再让模型去"猜"）

同一个作者在两个平台各挂一份同一个模组、标题完全一致，这是比"像"更硬的证据：
`author_sim == 1.0 且 title_sim >= 0.98` → 置信度直接抬到 **0.97**（`AUTHOR_SAME_BOOST`），
证据改写为 `author_same_title`（中文"同作者同名"）。

这条只在**模型分支**生效：slug 身份键相同本来就是 1.00，不需要抬；关系闸门（附加模组）也不受它影响。

实测（`data/stress_multi.json`）：`Cerulean`、`Adventure Dungeons`、`Galaxy Under Chaos` 这类
两边标题逐字一致的，从"模型算出来 0.96~0.99 刚好过线"变成"稳定在 0.97 且证据可解释"。

## 二、同作者异名 → 单独一份 companion.json

主结果只回答"要给你什么"，不该混进"为什么某两个像的东西没并"。所以拆成第二份文件：

```bash
python3 -m modmatch "create" --companion comp.json
```

主结果里只留一个指针：

```json
"companion": {"schema": "modmatch.companion/1", "same_author_groups": 5, "not_merged_pairs": 44}
```

companion 本体（schema `modmatch.companion/1`）：

```json
{
  "same_author": [
    {"author": "IThundxr", "author_key": "ithundxr",
     "entries": [{"id": "e1", "title": "Create", "status": "merged", "source_count": 2},
                 {"id": "e11", "title": "Create: Steam 'n' Rails", "status": "single", "source_count": 1}]}
  ],
  "not_merged": [
    {"left": {"id": "e1", "title": "Create"}, "right": {"id": "e3", "title": "Create: Copycats+"},
     "reason": "附加模组", "same_author": false}
  ],
  "stats": {"same_author_groups": 5, "not_merged_pairs": 44}
}
```

两个用途：

1. **`same_author`**：同一作者名下 ≥2 个**不同名字**的条目 → UI 显示成"该作者的其它模组"，
   用户一眼看出"这是同一个人做的两个模组"，而不是"系统判断不确定"。
   已经合并成一条的同名条目不会出现在这里（它们本来就是同一个模组）。
2. **`not_merged`**：被关系闸门挡下的每一对，带 `reason` 和 `same_author`。
   审核、申诉、调试都看这份，不用去翻主结果里的 `related`。

## 顺手修掉的一个分词坑

`Sodium Add-on: Substrate` 与 `Substrate`：`norm()` 把 `Add-on` 拆成 `add` + `on`，
附加标记丢了，于是模型给 0.884 并自动合并 —— 这是本轮压测里唯一的错并。
现在归一化前先把 `add-on / add on / addon` 合回 `addon`。

修完后 5 主题压测：**合并 117 对（少的那 1 对正是这个错并）、疑似错并 0 条、模型判定 8 对、漏配峰 0.336**。

## 结果

| 口径 | 第四轮后 | 现在 |
|---|---|---|
| 硬对集 精确率 / 召回 | 1.000 / 1.000 | 1.000 / 1.000 |
| 100×100 合并 | 42 | 42 |
| 5 主题合并 | 118（含 1 个错并） | **117（错并已去掉）** |
| 5 主题疑似错并 | 1 | **0** |
| 单测 | 58 | **67** |

测试：`tests/test_author.py`（9 个），覆盖抬分、证据名、异名不进主结果、companion 两个区块、
CLI 写出两份文件、结构自检。

---

# 第六轮：emoji / 颜文字 / 冷门同形字符

做法：拿 6 个真实热门模组名，往上面叠加 23 类装饰，共 252 个变体。
每个变体只改"外观"，答案已知——**它就是同一个模组**。同时反向测：两个不同模组各加同一个 🔥，不许因此更像。

装饰语料（`tests/special_chars.py`）：

- emoji：前缀 / 后缀 / 夹在词中（`Sod💧ium`）、国旗组合 `🇨🇳`、ZWJ 家庭 `👨‍👩‍👧‍👦`
- 颜文字：`(◕‿◕)`、`(╯°□°）╯︵ ┻━┻`、`٩(◕‿◕)۶`、`(｡•̀ᴗ-)✧`、`ʕ•ᴥ•ʔ`、`_(:з」∠)_`
- 冷门字符：全角、数学粗体 `𝐒𝐨𝐝𝐢𝐮𝐦`、小型大写 `ꜱᴏᴅɪᴜᴍ`、西里尔同形 `Ѕоdіum`、
  希腊同形、组合符叠加 `S̸o̸d̸i̸u̸m̸`、zalgo、零宽插入、变体选择符、不换行空格、窄空格、全角空格、
  `【】` `「」` `《》` `◤◢`、`™`、`★`、`⚡`、间隔号 `·`、注音 `˙ㄒ`、半角片假名、圈号 `①`

## 第一轮结果：252 个变体里 **125 个**被装饰搞崩了

不过其中大半是我自己测试写错了——把 `Sodium -> base` 模板替换用在 `Fabric API` 上，
生成了 `Fabric API Extra`，那本来就该判成两个模组。改成"逐字符变换"后，真实结果：

| 类别 | 结果 |
|---|---|
| emoji（含 ZWJ / 国旗 / 夹心） | ✅ 全过 |
| 颜文字（含括号里带字母的） | ✅ 全过 |
| zalgo / 组合符叠加 | ✅ 全过 |
| 全角 / 数学粗体 | ✅ 全过（NFKD 还原） |
| 括号装饰 / `™` / `★` / `⚡` / `①` | ✅ 全过 |
| 小型大写 `ꜱᴏᴅɪᴜᴍ` | ❌ 6/6 判成不同模组（0.00） |
| 西里尔同形 `Fаbrіс` | ❌ 1/6（0.54，刚好卡在 0.55 线下） |
| 希腊同形 `Fαbrιc` | ❌ 1/6 |
| 零宽插入 `So\u200bdi\u200bum` | ⚠️ 分被劈成 `so di um`（0.585，勉强命中） |

## 修了三个归一化缺陷

1. **同形字母不折叠**。`ᴄʟᴏᴛʜ` `Ѕоdium` `Ѕodium` 与拉丁原名的码位不同，特征全是 0。
   加了 `_CONFUSABLE` 表（小型大写 + 西里尔 + 希腊 → 拉丁），`norm()` 里先 `lower()` 再折叠，
   顺带修掉大写 `Ѕ`(U+0405) 漏折的问题。
2. **零宽字符被当成空格**。`So\u200bdi\u200bum` → `so di um`，一个词被劈成三个。
   改成先把 Unicode `Cf` 类（零宽空格、软连字符、方向控制符）**整段删掉**，再走后续归一化。
3. **抬分绕过通用名封顶**（上一轮引入的）。空标题 / 纯 emoji 标题的作者同名抬分，
   把 26 个垃圾对抬到 0.97 自动合并。现在抬分要求两侧标题都含"有身份的词"，
   否则回到 0.54 封顶。垃圾自撞从 26 条回到 18 条（且全是同 slug 的合理合并）。

## 修完的结果

| 指标 | 修前 | 修后 |
|---|---|---|
| 252 个装饰变体召回丢失 | 125（口径修正后 8） | **0** |
| 两个不同模组同名装饰误并 | 0 | 0 |
| 硬对集 精确率 / 召回 | 1.000 / 1.000 | 1.000 / 1.000 |
| 100×100 合并 | 42 | 42 |
| 5 主题合并 / 疑似错并 | 117 / 0 | 117 / 0 |
| 单测 | 67 | **73** |

现在 `🚀 Sodium ✨`、`(◕‿◕) Sodium`、`𝐒𝐨𝐝𝐢𝐮𝐦`、`ꜱᴏᴅɪᴜᴍ`、`Ѕоdium`、`S̸o̸d̸i̸u̸m̸`
全部和 `Sodium` 判成同一对，最低分 0.96；而 `Sodium 🔥` ✕ `Create 🔥` 仍然是 0.0 级的不相关。

测试：`tests/test_special.py`（6 个，含归一化断言 + 召回 + 精确），
探针：`tests/special_chars.py`（可复跑，`--json` 落 `data/special_report.json`）。

---

# 第七轮：动图图标（GIF / 动画 WebP）

用户想到"咱们有图标判定，那有个模组用的是动图，你测一下"。
结果这轮不是"加个能力"，而是**发现图标特征在动图上会给假证据**，反过来把它关掉。

## 先探底：热门池里到底有几张动图

119 张热门图标里 3 张是动画：

| 模组 | 格式 | 帧数 | 帧内相似度 | 跨平台相似度 |
|---|---|---|---|---|
| Clumps | GIF | 13 | 0.98 / 0.98 / 0.984 | 0.547 / 0.547 / 0.562 |
| Supplementaries | GIF | 147 | 0.70 / 0.66 | 0.672 / 0.688 / 0.641 |
| Applied Energistics 2 | 动画 WebP | 120 | 0.969 / 1.0 | Modrinth 侧同 slug 未配到对 |

对照分布：**无关图标对**的 dHash 相似度 均值 0.507、90 分位 0.609、
14 对真实同模对 均值 0.925 / 最小 0.547。

也就是说：动图让真对直接掉到"毫不相干"的分布里。原实现取首帧，
`Supplementaries` 首帧和 Modrinth 静态图的相似度只有 0.64 ——
这不是"有点像"，这是**噪声**。

## 想过的路子：多帧取最大

直觉是"多试几帧，取最像的那帧"。实测是亏的：

| | 真对 | 无关对（最大） |
|---|---|---|
| Clumps | 0.55 → **0.56** | 0.78 → 0.89 |
| Supplementaries | 0.67 → **0.69** | — |

真对几乎不动，无关对的上界被抬到 0.89 —— 因为任意两帧撞上一个"像"的组合，
概率本来就不低。**不采用。**

## 落地方案：能判"稳不稳"，不能判就闭嘴

`icons.py` 重写：

1. 最多取 **3 帧**（首 / 中 / 尾，`MAX_FRAMES=3`），算帧间两两 dHash 相似度，取最小值。
2. `intra ≥ 0.90`（`STABLE_INTRA`）→ `stable-anim`，说明动画只是轻微闪烁，
   首帧有代表性，正常参与打分。
3. `intra < 0.90` → `unstable-anim`，**返回 `None`**，上层按 `UNKNOWN=0.5`（未知）处理。
   宁可说"我不知道"，也不要塞一个既不像也不差值的东西进逻辑回归 ——
   那等于让模型拿噪声去投票。
4. 校验 `Clumps`(0.98 → 可用)、`Supplementaries`(0.66 → 未知)、`AE2`(0.969 → 可用)。

缓存同步升到 v3（JSON `{"v":3,"h":int|null,"why":...}`）。
v1/v2 的缓存是"只看首帧"算出来的，动图那批哈希是错的，**直接作废重算**，
不做兼容 —— 这里兼容等于把错误结论永久存下来。下载失败缓存 3 天（`ERROR_TTL`）。

顺手修了一个真 bug：CurseForge 那张 1.5MB 的 GIF 会 `IncompleteRead` 断流，
`fetch_bytes` 原来一次就抛。现在重试 3 次，CDN 抖动不再把图标判成 error。

## 影响有多大：很小，但要说清楚

| 模组 | 有图标 | 无图标（未知） | 判定 |
|---|---|---|---|
| Clumps | 0.992 | 0.990 | 合并（slug 短路） |
| Supplementaries | 0.995 | 0.990 | 合并（强证据） |

因为强证据（slug / 标题 / 作者 / 简介）已经占主导，图标在这两个例子里
只是"锦上添花"。真正的风险在**弱证据场景**：只有图标 + 模糊标题时，
一个错误的 0.55 会把真对压下去、或者把假对抬上来。所以这轮的收益是
"消掉一个会咬人的隐患"，不是"提高准确率"。

同时也明确了一条边界写进文档：**动图图标按不可用处理**，
所以 `Clumps` 这类模组的图标证据会从 `evidence` 里消失 —— 这是设计，不是 bug。

## 修完的结果

| 指标 | 值 |
|---|---|
| 单测 | 73 → **80**（新增 `tests/test_icons.py` 7 个：静态 / 稳定动画 / 不稳定动画 / sim(None) / 缓命 / 不可用也缓存） |
| 硬对集 精确率 / 召回 | 1.000 / 1.000，负例误并 0 |
| 100×100 合并 | 42 |
| 5 主题合并 / 疑似错并 | 117 / 0 |
| 特殊字符 252 变体召回丢失 | 0 |
| 脏数据 200 条异常 / 垃圾×热门误并 | 0 / 0 |
| 20000 组随机对 over_auto | 0 |

动图单测全程离线：用 PIL 现场合成静态 PNG、帧相同的 GIF、帧差异大的 GIF，
直接喂 `icons.hash_bytes()`，不依赖网络也不依赖具体模组。

---

# 第八轮：slug 分词（带杠的名字）与冒名校验

用户澄清了一件容易搞错的事：**连字符是结构，不是噪声**。
"`create-steam-n-rails`" 被他当成 `create | steam | n | rails` 解析，为的是把同一项目的
不同写法（`create_steam_n_rails`、`CreateSteamNRails`、`Create: Steam 'n' Rails`）聚到一起；
而"名字长得像、其实是想蹭"的，是另一类东西 —— **有人是恶意的**。

这两件事必须分开处理，混在一起就会出两种错：该合的没合（写法变体被当成两个模组），
不该合的合了（别人复刻的名字被当成同一个）。

## 一、把带杠的解析成词

`normalize.slug_words()`：`-` / `_` / `.` / 空格 / 驼峰 一律切词，再走 `norm()` 归一化
（NFKD、删零宽、同形字母折叠），因此 `Create: Steam 'n' Rails` 与 `create-steam-n-rails`
切出同一组词。`identity_key()` 改为"切词 → 去尾部加载器词 → 拼接"，三种写法全部得到
`createstemnrails`，走确定性短路 1.00。

`title_sim` 增加两个交叉口径：`jacc(pa.slugw, pb.tokens)` 与 `jacc(pa.tokens, pb.slugw)`。
效果是"一侧标题只有副标题"的场景被救回来：

| 场景 | 改前 | 改后 |
|---|---|---|
| `Steam 'n' Rails` ✕ `Create: Steam 'n' Rails` | 0.71（靠模型，勉强） | **1.00**（slug 身份） |

连字符切出来的词数也是语义边界：`create` ✕ `create-steam-n-rails` 是"基座 vs 副标题"，
`relation()` 判 `addon`，不合并 —— 这条不能省，否则 Create 会把它所有子模组吸进去。

## 二、冒名（恶意同名）

判定四条件（`features.impersonation`），全部满足才命中：

1. 作者对不上：`author_sim == 0`（账号改名 `jellysquid3` / `jellysquid` 按包含关系给 0.7，不算）；
2. 身份键不同（完全相同是"抢注同名"，另一档处理，见下）；
3. 一侧词集**严格包含**另一侧；
4. 差异词全部落在"权威 / 搬运 / 平台名"词表：`official` `real` `original` `genuine`
   `port` `fork` `reupload` `mirror` `crack` `better` `pro` `premium` `curseforge` `mc` …

命中 → 分数 0.00，`kind = different`，两端各挂一条 `lookalike`，companion 里单列
`name_lookalike`。**不合并、不标"疑似"** —— 这类包给用户合并了，等于让他下到别人的东西。

刻意不做的事：

- 不做模糊名字匹配。`sodlum`（改一个字母）在相似度上就是"不同模组"，本来不合并；
  为它专门建规则只会带来误报。
- 加载器词（`fabric` `forge`）不算冒名信号。`sodium-fabric` 是同项目分装，由
  `identity_key` 处理，不能被染成"冒名"。

真数据验证：热门 200 条两两交叉（约 2 万对），冒名命中 **0** 例 —— 热门池里没有这种包，
也说明词表没有乱开火。

## 三、抢注同名：合并但要报备

同 slug、作者完全对不上（`author_sim == 0`）的情况仍然按 identity 硬证据合并，
但会在 companion 的 `same_name` 里报出来，附一句"已合并；若确认是抢注请拆开"。
理由：账号改名与跨平台搬运都会造成这个形态，直接拆会伤到正版。

## 四、顺手修掉一个能毁掉信任的 bug

`pid` 缺失或来源内重复时，DSU 的节点键 `(source, pid)` 会塌陷 —— 两条不相干的模组
落进同一个节点，被"合并"成一条。这个 bug 是这轮注入恶意样本时露出来的：
测试数据里 pid 字段名写错，结果 `Sodium Official` 和 `Just Enough Items` 被并到了一起。

修法：`matcher._ensure_ids()` 在聚类前给缺失/重复的 pid 补合成 id，并记日志。
两个单测钉死它（`TestPidCollapse`）。

## 修完的结果

| 指标 | 值 |
|---|---|
| 单测 | 80 → **94**（`test_lookalike.py` 14 条：分词、写法变体、冒名四例、同作者不误报、pid 塌陷） |
| 写法变体（连字符/下划线/点/驼峰） | 全部 1.00 |
| 硬对集 精确率 / 召回 | 1.000 / 1.000，负例误并 0 |
| 100×100 合并 | 42 |
| 5 主题合并 / 疑似错并 | 117 / 0 |
| 特殊字符 252 变体召回丢失 | 0 |
| 脏数据 200 条异常 / 垃圾×热门误并 | 0 / 0 |
| 真实热门池冒名误报 | 0 / 20000 对 |

---

# 第九轮：敌意输入（假设平台被渗透 / 启动器被本地篡改）

用户的要求很直接：**假设有人在攻击启动器或平台，包括内部渗透。**
这轮不再是"数据脏了别崩"，而是"数据是敌意的，别被骗"。

先划清信任边界：模组名、作者、简介、图标、下载链接**全部是陌生人上传的内容**。
所以策略是"先限流再解析、先净化再比对"，而不是解析完发现不对再补救 ——
在聚合场景里，一条烂数据被当成证据，比它整条丢掉危害大得多。

## 一、显示层欺骗（最容易被忽略的一类）

U+202E（RIGHT-TO-LEFT OVERRIDE）能让 `Sodium` 在界面上显示成倒序；
`So\u200bdi\u200bum` 与 `Sodium` 肉眼完全一致。前者可以伪装成正版，
后者可以让同一个模组在列表里出现两次而用户看不出区别。这就是 Trojan Source 那套。

`normalize.norm()` 早就删了零宽字符（第六轮），但那是**比对层**；
**展示层**没有防线 —— 平台给的原始标题是直接进 UI 的。这轮补上：

`sanitize.clean_text()` 剥离双向控制符（U+202A–202E、U+2066–2069、U+200E/F）、
零宽与软连字符、控制字符、HTML 标签，NFKC 归一，截断到 512 字符，
并把命中的类别（`bidi` / `zero` / `tag` / `ctrl` / `truncated`）作为标记返回给审计。
标记不是给 UI 判断用的（UI 必须无条件转义），是给"这条为什么被处理过"留证据。

## 二、链接：启动器会把它直接交给系统

`sanitize.safe_url()` 只放行 `https` + 平台域名白名单。挡掉的：

| 输入 | 原因 |
|---|---|
| `javascript:alert(1)` | `scheme:javascript` |
| `file:///etc/passwd` | `scheme:file` |
| `data:text/html,<script>` | `scheme:data` |
| `https://modrinth.com@evil.com/x` | `userinfo`（视觉上是 modrinth，实际是 evil.com） |
| `https://127.0.0.1/a`、`https://169.254.169.254/…` | 内网/云元数据地址 |
| `https://modrinth.com/x\r\nHost: evil` | 换行注入（header/命令行） |
| 非 443 端口 | `port:8080` |

自有服务器域名用 `sanitize.allow_host()` 显式登记 —— 不是把规则放宽成"任意 https"。

## 三、SSRF 与重定向

接口地址也可能被配置文件注进来。`guard.check_url_target()` 在请求前判：
必须 https、不许内网/回环/链路本地/保留地址、不许 `0x7f` 这类伪装 IP。
重定向用一个自定义 handler 拦：**跳转目标同样要过白名单**，
否则"正常域 302 到 `http://127.0.0.1:8080/admin`"这一招就绕过去了。

明确不做 DNS 重绑定防护（要做就得上自定义 resolver，桌面启动器不值当）。

## 四、资源炸弹

对方的成本只有"发一个响应"，我们的成本是内存和 CPU。三处上限：

| 对象 | 上限 | 后果 |
|---|---|---|
| JSON 响应 | 8MB（读 `Content-Length`，超了不读） | 判为不可用 |
| 每来源条数 | 2000 | 截断并记日志 |
| 配对规模 | 40 万对（5000×5000 直接拒绝） | `BudgetExceeded`，不进入循环 |
| 图片体积 | 8MB | `bad-image` → 图标未知 |
| 图片像素 | 40MP（PIL 自带 89MP 太宽） | `too-many-pixels` → 图标未知 |
| 动图帧数 | 240 | `many-frames` → 图标未知 |

实测那张 9000×9000 的 PNG（压缩后几百 KB）在旧代码里会解出 324MB；
现在解码前就被拦下，成本和"文件不存在"一样。

## 五、权重与别名表：内部渗透最省事的路径

这是这轮最要紧的一条。模型 21 个参数、权重文件 900 字节。
把 `title_sim` 权重从 1.43 改成 40，**所有有共同词的模组都会被判成同一个**，
启动器不崩、不报错，只是"聚合有点怪"。不需要改代码，改一个 JSON 就够。

三道防线（`integrity.py`）：

1. **结构断言**：特征名与代码一致、`w/mean/std` 维度等于特征数、
   非数值一律拒绝 —— 维度错会静默算错分，所以这条**硬失败**，不给 strict 开关；
2. **量级断言**：单权重 `|w| ≤ 6`、`|b| ≤ 30`，挡住"把某一维放大十倍"；
3. **摘要**：`train/INTEGRITY.json` 存 weights / alias 的 sha256，
   `--verify` 比对，`MODMATCH_STRICT=1` 时不符直接拒绝加载。

别名表同理：它是"强制 1.00 合并"的开关，谁改它谁就能让任意两个模组合并。
校验"每组至少 2 项""同一 slug 不许出现在两组""组数不许异常膨胀"。

## 六、缓存与结果文件

- **图标缓存**：结构校验（v3、哈希在 `[0,2^64)`、`why` 在已知集合），
  非法条目丢弃重算。缓存目录可被共享/还原/恶意进程写，但它只是一份哈希，
  写错就重算，不会因此让"不同的图标看起来一样"。
- **结果文件**：`compat.check()` 增加"不变量"检查 —— 同一条目里同一来源出现两次、
  两个条目共用 `(source,id)`、url 不是可信 https、`confidence` 越界、
  `primary != offers[0]`。这些都是正常流程**不可能**出现的情况，出现即伪造。
  启动器每次读结果跑一遍，代价微秒级。

## 修完的结果

| 指标 | 值 |
|---|---|
| 单测 | 94 → **122**（`test_hostile.py` 28 条：bidi/零宽/HTML/协议/指令注入/SSRF/图片炸弹/帧炸弹/配对预算/权重篡改/维度错/别名注水/结果伪造） |
| 合并判定基线 | gold 1.000/1.000、100×100 42、5 主题 117/0、special 252 全过、fuzz 0 异常 |
| 正常条目误伤 | 0（冒名 2 万对命中 0；URL 白名单不影响平台链接） |
| `--verify` | 权重/别名表摘要一致 → `✓ 完整` |

## 一个诚实的边界

这套东西防的是"数据与文件的欺骗"，防不了"你装的 jar 是假的"。
聚合只负责"这是同一个模组"，不负责"这个模组的文件没被动过"。
真正装之前请用 `hashes`（sha1/sha512）比对下载到的 jar —— 这是唯一能证明
"你装的就是聚合时看到的那一个"的东西。写在 `SECURITY.md` 第 4 节里了。

---

# 第十轮：性能（不改任何判断结果）

这轮目标只有一个：同样的输入给出**逐对完全相同**的结果，但更快。
优化最怕"悄悄改了判断"，所以先立等价性测试，再动手。

## 一、配对从 n² 改成倒排索引

原来的做法是两两遍历，每对先过 `cheap_block`（共同词 / 身份键 / slug 前 4 字符 / 作者）。
判断是对的，但复杂度是 n²：500×500 就是 25 万次函数调用，2000×2000 是 400 万次 ——
第九轮那个"超 40 万对直接拒绝"的预算闸，本质是在给这个 n² 打补丁。

`_pair_index()` 把 `cheap_block` 的信号反过来建索引：以词、身份键、slug 前 3 字符、
作者、文件哈希、别名组为键，生成"有可能相关"的候选集。关键是**信号同源**：

- `cheap_block` 放过的对，索引一定能生成（前 3 字符开桶比前 4 字符更宽，只会多不会少）；
- 哈希与别名这两类不要求标题有共同词，单独建桶，否则会漏召回。

实测候选率：真实 5 主题池 300×300 是 **4169 / 90000 = 4.6%**，200 条热门池是 4.2%。
`tests/test_index.py` 用暴力路径（`brute=True`，保留全量两两）逐对比对分数与 `kind`，
断言候选集**完全相等** —— 这是"优化没改结论"的证据，不是估计。

## 二、编辑距离：先算上界，再用带状 DP

`lev_ratio` 是 O(n·m)，两条 256 字符的标题就要 6.5 万次内层循环。两处改进：

1. **字符多重集上界**：相似度 ≤ 共同字符数 / 较长长度。上界打不过当前已得分数
   就直接返回 0 —— 因为调用方取的是 `max()`，结果完全相同。
2. **Ukkonen 带**：只算 `|i-j| ≤ (1-floor)·len` 的对角带，整行都超界就提前判 0。

3000 组随机串 × 4 个 floor 验证：`exact > floor` 时带状结果与精确值逐位相同，
`exact ≤ floor` 时不会越界抬高。测试在 `tests/test_index.py::TestBandedDistance`。

## 三、配对预算改成"截断"而不是"拒绝"

原来 `check_pairs` 发现 5000×5000 直接抛 `BudgetExceeded`，整个查询失败。
但用户把自己服务器接进来、一次给几千条是很正常的事 —— 那样等于功能不可用。
现在索引先把候选压到几万条，再由 `clamp_pairs` 截断并记日志：能用，且明说被截了。

## 四、冷启动：图标并发取

最慢的从来不是算法，是下载。实测单张图标 CDN 延迟 ~1 秒，串行拿 200 张要 3 分钟，
而启动器第一次搜索就是这个体验。

`icons.dhash_many()` 用线程池并发预取：只做 IO，不做 CPU 密集的事，
每个失败只影响自己那一格（None = 未知）。并发度默认 16，`MODMATCH_ICON_WORKERS` 可调。

顺带修两件事：

1. **重试退避**：并发下立刻重试等于三倍压力打 CDN，更容易被限流 —— 改成 0.3s / 0.6s 退避；
2. **区分暂时性失败**：超时、429、5xx 记 `retry`（10 分钟后重试），
   404 / 解码失败记 `error`（3 天）。之前一次限流会让某张图标"未知"三天，纯属自伤。

## 五、数字

| 场景 | 改前 | 改后 |
|---|---|---|
| 冷启动 196 张图标 | 113.1s | **23.1s** |
| 热缓存 100×100 | 0.09s | 0.07s |
| 300×300 真实多主题池 | 1.39s | **0.89s** |
| 500×500 真实多主题池 | 2.47s→ | **2.38s** |
| 候选率（300×300） | 100% | **4.6%** |
| 5000×5000 | 抛异常，功能不可用 | 截断后可用 |

老实说 500×500 只快了 4%：候选集只有 4.6%，但每个候选的特征计算才是主成本
（描述 3-gram、加载器/版本 Jaccard、图标查表）。启动器实际一次查几十条，
这个量级已经不是瓶颈，继续压 500×500 属于过早优化。

## 六、回归：一个数字都没动

| 指标 | 值 |
|---|---|
| 单测 | 122 → **130**（`test_index.py` 8 条：索引/暴力逐对等价、哈希对、别名对、候选率、带状距离、预算截断） |
| 硬对集 | 1.000 / 1.000，负例误并 0 |
| 100×100 | 42 |
| 5 主题 | 117 / 疑似错并 0 |
| 特殊字符 | 252 变体召回丢失 0 |
| 脏数据 200 条 | 异常 0、垃圾×热门误并 0 |
| `--verify` | ✓ 完整 |

---

# 第十一轮：污染检查 + 原文回填

用户问了两件事：**"再来试一下有没有被污染的可能"**，以及**"吐出来的 JSON 得把平台返回的原文
也放进子记录里"**（免得以后维护还得另记一份"哪些是模型判的"）。

## 一、体检：发现三个真问题

写了 `tests/contamination_audit.py`，能跑的都跑一遍：评估泄漏、数据冗余、别名表、
硬对集、四类攻击回放、缓存抽样。第一次跑就抽出三条问题，全是真的：

### 1. 评估泄漏：训练集里混进了硬对集

`data/pairs.jsonl` 里有 **11 条**样本与 `train/gold_pairs.json` 是同一对
（`sodium ✕ sodium-extra`、`create ✕ create-steam-n-rails` 等）。
硬对集是人工核验的评估集，本该"不进训练"—— 混进去就是自己给自己出考题。
`pairs_hardneg.jsonl` 另有 3 条。

处理：从训练/硬负样本里剔除这 11+3 条，按身份键归一化后再比一次
（发现 `create-fabric ✕ createaddition` 与 `create ✕ createaddition` 归一化后同对，再剔 1 条），
**重训**。这是这次唯一真正影响模型的东西：

| | 泄漏版 | 去泄漏后 |
|---|---|---|
| 样本 | 889 | **877** |
| 验证集 acc / precision / recall / f1 / auc | 0.970 / 0.783 / 0.818 / 0.800 / 0.991 | **0.963 / 0.833 / 0.870 / 0.851 / 0.981** |
| 硬对集精确率 / 召回 | 1.000 / 1.000 | **1.000 / 1.000** |

指标略降但更可信 —— 之前那个 0.991 AUC 有小部分是背过答案背出来的。
硬对集现在是真的 holdout，仍然 11/11 全对。权重已重新封签（`--seal`）。

### 2. 同源灌水：20 条一样的记录 = 20 条结果

`DSU` 每个簇内每个来源最多一条，所以"同一来源里塞 20 条完全相同的记录"
不会被并成一条，而是**产生 20 个单平台条目**把界面刷满。这是最廉价的一种污染。

修：`_dedupe_same_source()` 在聚类前按 `canon_slug` 去重，保留下载量最高的一条。
这里踩了个坑：第一版用的是 `identity_key`，它会把尾部加载器词剥掉，
于是 `adventures-in-time` 与 `adventures-in-time-forge` 被判成重复 ——
**那是两个真实项目**，误删直接丢掉两次正确合并（117 → 115）。
改成 `canon_slug` 后恢复 117，同时灌水测试也过。

### 3. 标题可被"更长"劫持

`_pick_title` 原来是"取最长的标题"。这意味着任何人都能挂一个 300 字符的
`Sodium (OFFICIAL) [100% SAFE]` 盖住正版名字。改成**取下载量最高那个来源的标题**：
下载量是平台自己的账，改它的成本远高于改标题。测试钉死（`test_long_title_cannot_hijack_display`）。

另外两件已挡住、但这轮补了测试的事：

- **抢注同名**：同 slug 不同作者 → 仍然合并（identity 是硬证据），但条目带
  `needs_review: true`、companion 里单列 `same_name`，启动器提示"作者对不上，确认下"；
- **图标缓存张冠李戴**：缓存文件名是 url 的哈希，但把 A 的缓存文件复制成 B 的完全可行，
  这会让两个不相干图标"看起来一样"。现在缓存条目里存了 `u`（原 url），
  不匹配就重算（`test_copied_cache_entry_is_rejected`）。

## 二、原文回填：以后不用再记"哪条是模型判的"

`ModItem` 新增 `raw` / `raw_meta`，来自平台的原始 JSON 一路带到输出的 `offers[].raw`。
三条约束：

1. **不参与任何判定**。原文里塞 `hashes`、`icon_url` 也不会影响分数
   （`test_raw_cannot_inject_fields` 专门验这个）—— 它是搭车的证据，不是输入；
2. **同样是敌意输入**：所有字符串过 `clean_text`（剥双向/零宽/HTML）、
   嵌套深度 ≤ 4、列表 ≤ 20 项、单条 ≤ 4KB，超了标 `truncated`；
3. **可序列化**：NaN/inf 归 null，保证结果文件能被任何 JSON 解析器读。

同时条目新增 `decided_by`：`hash` / `slug`（含别名）/ `model` / `single` + 中文文案。
这就是用户要的"不用再另外维护一张表"：看结果就知道这条是哈希对上的、还是模型猜的。

## 三、结果

| 指标 | 值 |
|---|---|
| 单测 | 130 → **143**（`test_contamination.py` 13 条） |
| 污染体检 | **✓ 7 项全过**（评估泄漏 0、同源重复 0、攻击回放 4/4 未污染） |
| 硬对集 | 1.000 / 1.000，负例误并 0 |
| 100×100 | 42 |
| 5 主题 | 117 / 疑似错并 0 |
| 特殊字符 | 252 变体召回丢失 0 |
| 脏数据 | 异常 0、垃圾×热门误并 0 |
| 权重/别名表 | 已按去泄漏版重新封签，`--verify` ✓ |

复跑：`python3 tests/contamination_audit.py`（加 `--network` 会额外抽样重下图标比对缓存）。

---

# 第十二轮：拿"今天刚上架"的真实数据压（含今 vs 近 7 天交叉）

前十一轮用的都是热门榜 / 主题榜：那些模组已经被反复抓过，缓存里全有，特征是"熟的"。
这一轮换成**当天新上架**的条目——标题更随性、简介更短、图标没缓存、同人跨平台发布的时序差
最明显。口径：Modrinth `index=newest`，CurseForge `sortField=11`（ReleasedDate）。

## 一、先修掉一个会毁掉全部结论的分页 bug

抓完发现 CurseForge 100 条里 **49 条是重复的**（同 `id`），而且第一页第 2 条 = 第二页第 1 条。

原因：CF 的 `index` 参数**不是页码，是条目偏移**。我按页码传 `index=1`，它就从第 1 条开始又给 50 条，
于是两页重叠 49 条。实测确认：

| 请求 | 返回首条 id |
|---|---|
| `pageSize=5&index=0` | 1851255 |
| `pageSize=5&index=50` | 1850327（明显跳到更早的条目段） |

改成 `index = 已收集条数` 后 100 条无重复。顺带加两道保护：按 `id` 去重；**一页全是重复就 break**
（否则翻页永远推进不了，会死循环——第一次跑就卡在这里被手动掐掉）。

## 二、今天 100 × 100：合并 0，候选率 0.85%

| 指标 | 值 |
|---|---|
| 条目 | Modrinth 100（2026-12-04~12-05）/ CurseForge 100（2026-12-05） |
| 候选对 | **85 / 10000 = 0.85%** |
| 进入打分 | 3 对 |
| 合并 | **0**（哈希 0 / 标识 0 / 模型 0） |
| 疑似、边缘候选 | 0 / 0 |
| 耗时 | 匹配 0.23s 级（热路径未退化） |

这个 0 是**真 0**，不是漏并：两平台当天的上新几乎没有同一件东西。但"0 合并"单独拿不出来当证据，
所以补了下半段。

## 三、今 vs 近 7 天交叉：3 对，人工核验全对

新模组常见的真实形态是"先发 Modrinth，过两三天才发 CurseForge"。所以把**今天上架的 100 条**
分别和**对平台最近 7 天（2026-11-28 起）的全部新条目**（MR 392 / CF 439）交叉配对：

| 候选对 | 打分 | 达到疑似线 |
|---|---|---|
| 43900 + 39200 = 83100 | 32 对 | **3 对** |

三条逐条核验：

| 分数 | Modrinth | CurseForge | 判定依据 | 核验 |
|---|---|---|---|---|
| 1.000 | Golden Age Cloth（MCLegacy360Edition） | Golden Age Cloth（Necromancerkai） | 身份键相同 | 简介几乎逐字一致，同一件作品换了发布账号名 → **合并正确，但作者名不一致，建议挂人工复核** |
| 1.000 | Enlarge Reduce（Fealtous） | Enlarge Reduce（Fealtous） | 身份键相同 | 同作者同简介 → **正确** |
| 0.985 | Squid Milk（QuantumV） | Unique Squid Milk（QuantumV） | 模型 + 同作者 | 同作者、同简介，CF 侧改名为 "Unique Squid Milk" → **正确**（改名放行生效） |

第一条正是这套设计里唯一的软肋：**跨平台用不同账号名发布**时，身份键（slug）会把它们并起来，
但作者字段对不上。分数是 1.00，程序没理由拦——所以这类簇会带 `decided_by=slug`，
启动器侧应当对"身份键命中但作者不一致"的簇显示来源与作者，让人一眼能看出来。

## 四、顺手做了两件收尾

1. **语料落盘可复用**：`data/corpus/new_2026-12-05.json`（200 条真实 title/slug/authors/description/
   date_created，标注了采集口径）。`tests/fuzz_robust.py` 与 `tests/special_chars.py` 新增
   `--corpus <file>`，直接把这 200 条当输入池：

   | 用新语料跑 | 结果 |
   |---|---|
   | 脏数据 × 400 条池（热门 200 + 语料 200） | 异常 0、垃圾×真实自动合并 0、通用词互撞 0/190 |
   | 特殊字符 252 变体（基准换成新语料标题） | 召回丢失 **0 / 252**；两件不同模组都加 🔥 时 1/5 越过疑似线（0.61） |

   那个 0.61 值得记一笔：`The Last Council` 与 `The Quiet Below` 是**同作者同系列的两件不同作品**
   （都基于 Chronicle Core，简介句式相同）。它落在疑似档、**没有**自动合并——这正是第五轮
   "同作者异名只出 companion、不并簇"的预期行为；同时说明同作者相似简介会把分数顶到 0.6 附近，
   属于"值得人看一眼"的区间，不是误并。

2. **回归**：单测 **143 全绿**，`--verify` 权重/别名表完整。

## 五、这一轮的数字

| 指标 | 值 |
|---|---|
| 今日 100×100 | 候选 0.85%，合并 0，误并 0 |
| 今 vs 近 7 天（8.3 万对） | 疑似线以上 3 对，人工核验 **3/3 正确** |
| 新语料模糊测试 | 异常 0，误并 0 |
| 特殊字符（新语料基准） | 252/252 召回 |
| 单测 | 143 ✓ |

复跑：

```bash
MODMATCH_CF_KEYFILE=<keyfile> python3 tests/stress_new.py --limit 100 --refresh --cross-days 7
python3 tests/fuzz_robust.py --corpus data/corpus/new_2026-12-05.json
python3 tests/special_chars.py --corpus data/corpus/new_2026-12-05.json
```

---

# 第十三轮：换更大样本、更长窗口再压一次

第十二轮是 100×100 + 近 7 天。这一轮把三处都放大：每边 **200 条**、交叉窗口拉到 **30 天**
（Modrinth 600 / CurseForge 645）、再加一段"**新上架 × 热门池**"——专门抓重传热门或蹭热门名字的条目。
采集时间同样是当天，Modrinth 覆盖 2026-12-01~12-05，CurseForge 全在 2026-12-05。

## 一、今天 200 × 200：合并 1 条

| 指标 | 值 |
|---|---|
| 条目 | Modrinth 200 / CurseForge 199（去重后） |
| 候选对 | 152 / 39800 = **0.38%**（比 100 条档更低，样本越大越稀） |
| 合并 | **1**（`Veylith Research Outpost`，身份键命中） |
| 疑似 / 边缘 | 0 / 0 |

`Veylith Research Outpost` 两边同为作者 `SkyArchitec`、简介逐字一致 → 合并正确。
一个附带发现：它两边的简介开头都是 "This datapack adds…"，**datapack 型模组**照样出现在
`project_type:mod` / `classId=6` 的返回里。聚合逻辑不用改（它确实是同一个项目），但如果启动器要按
"模组/数据包"分类展示，得从简介或分类字段自己判，平台不保证。

## 二、今 vs 近 30 天（19.9 万对）：7 对，去重后 6 件

| 分数 | Modrinth | CurseForge | 依据 | 核验 |
|---|---|---|---|---|
| 1.000 | Veylith Research Outpost（SkyArchitec） | 同名（SkyArchitec） | 身份键 | 同作者同简介 → **正确** |
| 1.000 | Control Freak（craisinlord） | Control Freak（CraisinLord,laynce） | 身份键 | 同作者（大小写不同 + CF 多一个共同作者）→ **正确** |
| 1.000 | Crash Landing（EroZeq） | 同名（EroZeq） | 身份键 | 同作者同简介 → **正确** |
| 1.000 | Enlarge Reduce（Fealtous） | 同名（Fealtous） | 身份键 | 同上 → **正确** |
| 1.000 | Golden Age Cloth（MCLegacy360Edition） | 同名（Necromancerkai） | 身份键 | 简介高度相似但**作者名完全不同**，两边都没有源码链接可对证 → **判定存疑，标人工复核** |
| 0.985 | Squid Milk（QuantumV） | Unique Squid Milk（QuantumV） | 模型 + 同作者 | CF 侧改名 → **正确** |

净精度 5/6 明确正确、1/6 存疑（合并结果本身最可能对，但作者归属没法自证）。

`Control Freak` 这条顺手验证了一个之前没专门测过的点：作者列表**大小写不一致、且一边多一个合作者**
时，仍然认成同作者。这条不是靠"字符串相等"，是靠归一化后集合有交集。

`Golden Age Cloth` 则是这套设计里必须承认的软肋，与第十二轮同一条：**同 slug + 不同作者名**。
身份键在前，作者对不上也只能合，程序没有依据拆开。所以 `decided_by=slug` 的簇在启动器里
应该把两侧来源、作者、"合并依据"一起显示出来——让人五秒内能看出"这是换号发的"还是"这是两个同名东西"。

## 三、新上架 399 条 × 热门池 200 条：疑似线以上 0 对

这一段是为"**蹭热门**"准备的：新上架的条目里如果出现"重新打包热门模组""拿热门名字抢注"，
就会在这一步暴露。结果 0 对——这一天的 399 条新项目里没有一个和热门榜 200 条撞到 0.55 以上，
说明冒名闸门（第八轮）与通用词上界（`CAP_GENERIC`）在真实新数据上依然压得住。

## 四、回归

| 项 | 结果 |
|---|---|
| 脏数据（热门 200 + 新语料 400，池 600） | 异常 0、垃圾×真实自动合并 0、通用词互撞 0/190 |
| 特殊字符 252 变体（新语料基准） | 召回丢失 0/252，交叉误并 1/5 仅到 0.61（疑似档，不并簇） |
| 单测 | 143 ✓ |
| 权重/别名表 | `--verify` ✓ |

语料已扩到 **400 条**（`data/corpus/new_2026-12-05.json`），两段 200 条上新各取 200，字段同前。

## 五、这一轮的数字

| 指标 | 值 |
|---|---|
| 今日 200×200 | 候选 0.38%，合并 1，疑似 0，误并 0 |
| 今 vs 近 30 天（19.9 万对） | 疑似线以上 7 对（去重 6），明确正确 5，存疑 1 |
| 新上架 × 热门（7.98 万对） | 疑似线以上 **0** |
| 脏数据 / 特殊字符 | 0 异常 / 252 召回 |
| 单测 | 143 ✓ |

复跑：

```bash
MODMATCH_CF_KEYFILE=<keyfile> python3 tests/stress_new.py --limit 200 --refresh --cross-days 30 --pool-cap 600
```

---

# 第十四轮：钠生态 + 地毯生态专项（同名高发区）

前十三轮都是"随机取样"。这一轮换打法：专挑**同名、同系列、同人拆号**最密集的两个生态，
用三个词各拉 100+100：`sodium` / `carpet` 英文，`钠` / `地毯` 中文。
这一类数据的特点是——**绝大多数同名对其实是同一个模组的两个平台号，但一定有少数不是**。

## 一、先记两条平台事实（比模型本身更值钱）

| 查询词 | Modrinth | CurseForge |
|---|---|---|
| `sodium` | 100 条（43 条标题含 sodium） | 100 条（45 条标题含 sodium） |
| `carpet` | 100 条 | 100 条（76 条标题含 carpet） |
| `钠` | **2 条** | 100 条，但标题含"钠/sodium"的只有 **1 条** |
| `地毯` | **1 条** | 100 条，标题含"地毯/carpet"的 **0 条** |

结论很直接：

1. **Modrinth 的中文检索基本是废的**（中文词进去只回 1~2 条）。
2. **CurseForge 的中文检索更坑**：它一定会给你 100 条，但内容几乎全无关——
   一个"地毯"查询回来的全是和地毯没关系的东西。**它不报空，它报垃圾。**
   如果启动器把用户输入的中文直接丢给 CF，用户会看到 100 条莫名其妙的结果，
   而且以为"这聚合器坏了"。

所以中文必须先在本地做词表映射（钠→sodium、地毯→carpet、优化→optimization），
再拿英文去查两个平台。这一条与聚合算法无关，但不做的话前面所有精度都白搭。

## 二、钠生态：100×100 → 52 簇，其中 51 自动

`sodium` 这一档是"同人双平台"最密集的地方：一个作者在 Modrinth 发、在 CurseForge 同步，
连简介都照抄。52 簇合并里 51 簇是自动判定的。

一处显眼发现：同名但**真的是两个模组**的，就在这一档里：

| Modrinth | CurseForge | 处理 |
|---|---|---|
| CarpetGUI（ryan100c，"An easy to use GUI for CarpetMod"） | Carpet GUI（Piscescup，"A graphical workspace for Carpet and supported Carpet addons"） | **不合并**，互标"同名待确认" |
| Sodium Profiles（Knightiix） | Sodium Profiles（IXSG，简介是 "Slug: … Summary: …" 这种机器生成体） | **不合并**，互标"同名待确认" |

第二条尤其值得看：旧逻辑里"slug 相同"是硬证据，这两个会以 1.00 直接并成一条，
用户点开只看到一个 Sodium Profiles，另一个被吃掉。现在它们各自成条，互相挂链接。

## 三、地毯生态：100×100 → 36 簇，其中 35 自动

carpet 这一档更狠：Carpet 本体、Carpet Extra、TIS / TCTC / AMS / IGNY / LMS / FGA / PRY / LIR …
十几个"XX Carpet Addition"，作者名在两边还各不相同（`Fallen_Breath`/`fallen-breath`、
`1024_byteeeee`/`wendavid552`、`76561199154821679`/`jasonxue`）。

36 簇合并中 8 条被标"同名但作者对不上，已合并待确认"（`same_name_conflict`），
典型是维护者账号不同：

| 已合并待确认 | 两侧作者 |
|---|---|
| Carpet | altrisi ↔ gnembon |
| Carpet Extra | altrisi ↔ gnembon |
| Carpet-Fixes | FX ↔ FX_PR0CESS |
| Carpetlogging | AppleNButter ↔ AppleO3 |
| carpet-lir-addition | Lavro ↔ Lavr0v0 |

这些**都在语义上是对的**（原作者的仓库 + 后来接手维护的人），但程序不该假装自己知道，
所以照旧合并、同时进 companion 的 `same_name` 报备，界面上给一句"作者不一致，请确认"。

真正的两件不同东西被分开了：

| 未合并（同名待确认） | 为什么 |
|---|---|
| CarpetGUI ↔ Carpet GUI | 描述完全不同，两个人各做的 GUI |
| Carpet Trapdoors ↔ Carpeted Trapdoors | 一个"把活板门伪装成地毯"，一个"地毯当活板门"，是两个思路 |
| Forge Carpet ↔ Forged Carpet | Cjsah 的 fabric-carpet 移植 vs Deadly 的技术工具箱，两码事 |
| Carpet Sky Additions ↔ Carpet Sky Additionals | 不是同一件（差一个 s 的抢注型命名） |

## 四、为这一轮改的三处（都有回归证据）

**1. 作者尾号归一。** `frenk02` / `frenk012`、`jellysquid3` / `jellysquid` 是同一个人的两个平台账号。
判作者相似时，去掉尾部数字再比一次（≥4 字符才生效，避免 `Player1`/`Player2` 互认）。
`NeoPoculus`（Frenk02 ↔ Frenk012）因此从"作者对不上"变回正常合并。

**2. 同作者改名抬分（`RENAME_SAME_AUTHOR=0.93`）。**
`Sodium Extras` ↔ `Sodium/Embeddium Extras`（同 Txni、简介 0.94 相似、标题只差 "/Embeddium"）
原本卡在 0.50 落不进。现在的规则是：**同作者 + 简介 ≥0.90 + 标题 0.60~0.98** → 抬到 0.93 并记 `rename` 边，
且这条边不受"标题必须 ≥0.80"的护栏约束（标题本来就不像，是作者与简介在作证）。
通用名（API / Library）不享受这条，防止有人用通用名绕过封顶。

**3. 同名闸门（这轮最重要的一处）。**
规则：**标题几乎一样（≥0.90）+ 作者完全对不上（0.0）+ 简介也不像（<0.50）** → 不许自动合并。

- 如果 slug 也相同 → 不合并，改标 `same_name_pending`（"同名待确认"），两条互挂链接；
- 如果走过去是模型路径 → 分数封在 0.60，进疑似档，同样标 `same_name`。

同时保留原有的"同名 + 作者对不上 + 简介一致 → 合并但报备"（Carpet/Ender Storage 这类）。

## 五、回归：一个数字都不能掉

| 数据集 | 改动前 | 改动后 |
|---|---|---|
| 硬对集（21 对） | P 1.000 / R 1.000 / 误并 0 | **P 1.000 / R 1.000 / 误并 0** |
| 热门 100×100 | 42 簇 | **42 簇** |
| 5 主题 | 117 对 | **116 对**（少的那 1 对是"同名不同作者"，现在挂在"同名待确认"里） |
| 钠 / 地毯 | 54 / 38 簇 | **52 / 36 簇**（少掉的正是 CarpetGUI、Sodium Profiles 这类假合并） |
| 单测 | 143 | **147**（`test_same_name.py` 4 条：同名不同作者不并、同名同简介并+报备、同作者改名要并、作者尾号） |

## 六、这一轮的数字

| 主题 | MR | CF | 簇 | 合并 | auto | suspect | 同名已合并待确认 | 同名未合并待确认 |
|---|---|---|---|---|---|---|---|---|
| sodium | 100 | 100 | 148 | 52 | 51 | 1 | 4 | 2 |
| carpet | 100 | 100 | 164 | 36 | 35 | 1 | 8 | 6 |
| 钠 | 2 | 100 | 102 | 0 | 0 | 0 | 0 | 0 |
| 地毯 | 1 | 100 | 101 | 0 | 0 | 0 | 0 | 0 |
| 合计 | — | — | — | **88** | **86** | 2 | 12 | 8 |

复跑：

```bash
MODMATCH_CF_KEYFILE=<keyfile> python3 tests/stress_sodium.py --fetch   # 重采
python3 tests/stress_sodium.py                                        # 用缓存复算
```

---

# 第十五轮：把 jar 下下来看 modid（抽检 + 定案）

前十四轮的证据都来自平台**接口字段**：标题、简介、作者、slug、图标。这一轮换成**下载模组文件本身**——
`fabric.mod.json` / `mods.toml` 里的 `modid` 是作者自己写进去的，两个平台发同一个模组，
modid 必然一样；两个同名但不同的模组，modid 必然不一样。这是比任何相似度都硬的证据。

## 一、抽检：96 对，82 对得上，0 错

对象是第十四轮的钠/地毯两个生态：88 个合并簇 + 8 个"同名待确认"对，逐对下两侧的包比 modid。

| 结果 | 数量 |
|---|---|
| 合并簇且 modid 有交集（判对） | 82 |
| 合并簇但 modid 不同、或未合并但 modid 相同（判错） | **0** |
| 一侧拿不到 jar（无法判定） | 14 |
| 合计 | 96 |

那 14 个不是网络问题，是 **CurseForge 作者的"禁止第三方分发"开关**（`allowModDistribution=false`）：
文件列表里 `downloadUrl` 是 null，改用 `POST /v1/mods/{id}/download-url` 也返回 404。
这一条无解——绕过它就等于无视作者的授权选择。所以这些条目只能标"无法定案"，绝不猜。

顺带记两个接口细节（都踩过）：

1. CF 取下载地址是 **POST + JSON body**（`{"fileId": ...}`），用 GET 一律 404；
2. 下载失败的负结果**不能进缓存**——一次 CDN 抖动会把它锁死 7 天，后面所有的抽检都"拿不到"。

## 二、把 modid 变成证据：`--deep`

新增 `modmatch/jar.py`：取最新可下载文件 → 限 40MB → 解压只看几个元数据文件（fabric.mod.json /
quilt.mod.json / META-INF/mods.toml / neoforge.mods.toml / mcmod.info）→ 抽 `modid`，
顺手校验平台给的 sha1。

`match_pairs(deep=True)` / `modmatch --deep` 会对**差一点定案**的对（分数 ≥0.45 或标题 ≥0.90，
且还没有哈希/标识证据）下 jar：

- 两侧 modid 有交集 → 直接 1.00，`decided_by=modid`（"jar 内 modid 一致"）
- modid 不同 → 直接 0.00，`kind=different`
- 一侧拿不到 → 保持原判

预算：一次搜索最多 24 对，8 并发，结果缓存 7 天。不设上限的话，"Create" 这种全站带同一个词的
主题能凑出上百对落在这个区间——实测把 40 对串行跑掉 463 秒，并发 + 收紧预算后是 145 秒（冷缓存）。

## 三、deep 到底改了什么（三个生态，逐对核过）

### sodium：52 → 53 簇，8 对被 jar 改动

| Modrinth | CurseForge | 分数 | modid |
|---|---|---|---|
| Sodium Extras | Sodium/Embeddium Extras | 0.93 → **1.00** | `sodiumextras` |
| Sodium Options Mod Compat | Sodium/Embeddium Options Mod Compat | 0.93 → **1.00** | `sodiumoptionsmodcompat` |
| Podium | Podium (Pojav x Sodium) | 0.52 → **1.00** | `podium` |
| Titanium | Titanium (Sodium) | 0.56 → **1.00** | `titanium` |
| Sodium Extras | Sodium Extra | 0.39 → **0.00** | `sodiumextras` ≠ `sodium-extra` |
| TexTrue's Rubidium Options | TexTrue's Embeddium Options | 0.93 → **0.00** | `reeses_sodium_options` ≠ `textrues_embeddium_options` |

最后一条是这轮最有价值的发现：**同一个作者的改名版**（Rubidium→Embeddium 那波），
标题极像、简介也像，模型给 0.93，看上去该并——但 modid 差一个词，是两个独立项目。
只靠字段永远分不出来，下 jar 一眼就看出来了。

### carpet：36 → 38 簇，11 对被 jar 改动

补上的：`More Carpets` ✕ `More Carpets - BlackWolf Design`（0.00 → 1.00，`morecarpets`）、
`Bark Carpets` ✕ `Exline's Bark Carpets`（0.46 → 1.00，`barkcarpets`）、
`Carpet Trapdoors` ✕ `Carpeted Trapdoors`（0.59 → 1.00，都叫 `carpettrapdoors`）。

砍掉的：`Forge Carpet` ✕ `Forged Carpet`（`carpet` ≠ `forgedcarpet`）、
`Carpet Sky Additionals` ✕ `Carpet Sky Additions`（`carpet-sky-additionals` ≠ `carpetskyadditions`）、
`Flying Carpet` ✕ `Flying Carpets`（`carpet-flying` ≠ `flyingcarpet`）、
`Carpet SDK Additon` ✕ `Carpet LMS Addition`。

`Carpet Trapdoors` 与 `Carpeted Trapdoors` 这一对值得单说：两边作者不同、简介一个是
"把活板门伪装成地毯"、另一个是"地毯当活板门"，人看着就是两件东西；但 modid 都是
`carpettrapdoors`——**这两个包在客户端里本来就装不到一起**。合并 + 报备（`same_name_conflict`）
才是对用户有用的结论：他会看到"这两个其实会冲突"。

### create（新增主题）：100+100 → 49 簇，7 对被 jar 改动

| 分数变化 | 一对 | modid |
|---|---|---|
| 0.00 → **1.00** | Create Crafts & Additions ✕ Create Crafts & Additions | `createaddition` |
| 0.00 → **1.00** | Create Big Cannons ✕ Create Big Cannons | `createbigcannons` |
| 0.00 → **1.00** | Create: Diesel Generators [Fabric] ✕ Create: Diesel Generators | `createdieselgenerators` |
| 0.53 → **1.00** | [DEPRECATED]Create Enchantment Industry ✕ Create: Enchantment Industry | `create_enchantment_industry` |
| 0.84 → **1.00** | Create: Hypertubes ✕ Create: Hypertubes | `create_hypertube` |
| 0.47 → **0.00** | Create: Structures ✕ Create: Rustic Structures | `create_structures` ≠ `create_rustic_structures` |

前三条原来是 **0.00**——被"冒名闸门"直接判死的（标题严格包含 + 作者对不上，
正是第八轮防抢注的规则）。规范名里带 `[DEPRECATED]` 前缀、或一边标题多了 `[Fabric]` 后缀时，
字面包含关系成立，闸门就误杀了真对。jar 一开，6 对全部恢复。

这说明一件事：**冒名闸门是一把"宁可错杀"的刀**，在 `--deep` 模式下应当允许 modid 翻案；
默认（快速）模式下还是保守拒掉，因为没法为它付下载代价。

## 四、回归

| 项 | 结果 |
|---|---|
| 单测 | 147 → **154**（`test_jar.py` 7 条：fabric/toml 依赖不误认/mcmod.info/非 zip/无元数据/verdict 三态/多 id 交集） |
| 硬对集 | P 1.000 / R 1.000 / 负例误并 0（deep 与不 deep 一致） |
| 热门 100×100 | 42 簇不变；deep 用时 0.1s（全是标识命中，不需要下 jar） |
| 钠 / 地毯 / Create | 53 / 38 / 49 簇，全部 auto，suspect 0 |
| 权威校验 | `--verify` 权重与别名表完整 |

## 五、这一轮的边界（说清楚，别指望它万能）

1. **覆盖率不是 100%**：96 对里 14 对（15%）因为作者关了 API 分发拿不到包。
   这 14 条只能维持原判，别假装定案了。
2. **modid 相同 ≠ 同一个项目**：有人会把别人的 modid 抄进自己的包（这就是 `Carpet Trapdoors` 那对）。
   所以 modid 一致但作者对不上、简介也不像时，仍然会挂 `same_name_conflict` 让人看一眼。
3. **deep 适合"校准/复核"，不适合每次搜索都开**：冷缓存 6.7s（sodium）/ 14.2s（carpet）/
   145s（create）。启动器里应当只在用户点"这条为什么合并"或后台巡检时跑。
4. **modid 现在是真证据了，但没进模型权重**：它是确定性证据（1.00 / 0.00 两档），
   不需要训练，也不该被权重稀释。权重文件保持 929 字节不变。

复跑：

```bash
MODMATCH_CF_KEYFILE=<keyfile> python3 tests/spotcheck_jars.py        # 抽检 96 对
MODMATCH_CF_KEYFILE=<keyfile> python3 -m modmatch "sodium" --deep    # 线上带定案
```

---

# 第十六轮：下载源聚合（先看 BMCLAPI 文档，再决定怎么接）

需求是"加个 BMCLAPI 的 CurseForge 下载聚合"。先查文档，结论和预期不一样，所以做法也跟着变了。

## 一、文档里到底有什么

官方文档站是 `https://bmclapidoc.bangbang93.com/`，页面是 JS 渲染的，直接抓 HTML 拿不到接口，
得把它加载的 `assets/main.bundle.js` 拉下来看。里面列出的**全部** `bmclapi2.bangbang93.com` 路径：

| 覆盖对象 | 路径 |
|---|---|
| Mojang 元数据 | `/mc/game/version_manifest.json`、`/mc/game/version_manifest_v2.json`、`/version/:version/:category` |
| 资源文件 | `/assets` |
| Maven（Forge/Fabric/Quilt/NeoForge 等） | `/maven`、`/maven/net/neoforged/forge`、`/maven/net/neoforged/neoforge` |
| Forge | `/forge/download`、`/forge/download/:build`、`/forge/minecraft`、`/forge/minecraft/:id`、`/forge/list/:offset/:limit`、`/forge/last`、`/forge/promos` |
| Fabric / Quilt | `/fabric-meta`、`/quilt-meta` |
| NeoForge | `/neoforge/list/:mcversion`、`/neoforge/version/:version`、`/neoforge/version/:version/download/:file`、`/neoforge/meta/*` |
| OptiFine | `/optifine/:mcversion`、`/optifine/:mcversion/:type/:patch`、`/optifine/versionList` |
| LiteLoader | `/liteloader/list`、`/liteloader/download` |
| 其它 | `/mirrors/authlib-injector`、`/java/list`、`/openbmclapi/sponsor` |

**没有任何 CurseForge 路径。** 文档总述里也写得很清楚：BMCLAPI 解决的是"Forge 和 Minecraft 官方
Amazon S3 速度慢"，多源合一后只对上面这些树做 100% 兼容。

实测三条"猜出来的"路径，也都不存在：

| 试的地址 | 结果 |
|---|---|
| `/mc/game/version_manifest_v2.json`（官方支持的，作对照） | **206**（在线，2.1s） |
| `/files/8907/966/argus-fabric-mc26.3-0.9.1.jar` | **404** |
| `/curseforge/v1/mods/1575740` | **404** |
| `mediafilez.forgecdn.net/files/8907/966/…`（CF 官方 CDN 直链，无签名） | **403** `AccessDenied` |

也就是说：**BMCLAPI 现在帮不上 CurseForge 的包**；而 CF 自己在"作者禁止第三方分发"时，
API 的 `downloadUrl` 是 null、`POST /download-url` 返回 404、CDN 直链要求签名。三条路全断。

## 二、所以做的是"下载源聚合"，不是"接一个不存在的接口"

新增 `modmatch/mirror.py`：一个文件 → 一条候选源链 → 逐个试 → 记下谁成功了。

```
MODMATCH_MIRRORS="cf-api,cf-api-post,bmclapi,custom:https://mirror.kbs.local/files/{path}/{fileName}"
```

| 源 | 说明 |
|---|---|
| `cf-api` | 文件自带的 `downloadUrl`（作者允许时才有） |
| `cf-api-post` | `POST /v1/mods/{id}/download-url` 换临时地址（注意是 POST，GET 一律 404） |
| `mr-api` | Modrinth 文件自带地址 |
| `bmclapi` | 按 `files/{id//1000}/{id%1000}/{fileName}` 拼；实测 404，**探一次就标记 unsupported 并缓存 24h**，之后直接跳过，不再浪费请求 |
| `custom:<https 模板>` | 自建镜像。占位符 `{fileId}` `{path}` `{fileName}` `{modId}`，只有 https 才接受 |

默认只开 `cf-api,cf-api-post,mr-api`：官方两条足够覆盖 99%，多一条镜像就多一份隐私与信任成本，
要开就显式开。BMCLAPI 那条留在代码里是**为了将来**——真支持了，改一个配置就行，不用改代码；
现在它会被缓存标记成 unsupported，不会一次搜索打三次 404。

每次下载的 `via`（最终用哪个源）和 `attempts`（每个源的状态与毫秒）都会写进 jar 缓存和结果文件：

```json
{"via": "cf-api", "attempts": [{"src": "cf-api", "status": "ok", "ms": 2801}]}
```

失败时也一样，能直接看出是"没地址"还是"404 还是 403"：

```json
{"src": "cf-api", "status": "no-url"},
{"src": "cf-api-post", "status": "temp-url:HTTP 404 for .../mods/1511572/download-url"}
```

## 三、数字没变，但失败原因现在写清楚了

打开全链（`cf-api,cf-api-post,bmclapi,mr-api`）重跑第十五轮的 96 对抽检：

| 指标 | 结果 |
|---|---|
| modid 对得上 | **82** |
| 判错 | **0** |
| 无法判定 | **14**（原因全部是 `allowModDistribution=false`：`cf-api` 无地址 + `cf-api-post` 404） |
| 通过镜像取到的包 | 0（没有可用 CF 镜像，符合文档结论） |

这 14 个不是"再努力一下就能拿到"，是作者的选择 + CDN 签名机制的双重限制。
把它写成 `error` 而不是 `unknown`，比假装合并过要诚实。

## 四、回归

| 项 | 结果 |
|---|---|
| 单测 | 154 → **161**（`test_mirror.py` 7 条：默认链、自定义模板、http 被拒、`{path}` 计算、无地址返回空、模板展开、缺文件信息返回空） |
| 抽检 | 82 / 0 / 14，与上一轮一致（没为了"更全能"乱并） |
| 硬对集 / 热门 100×100 | 不变（P/R 1.000、42 簇） |
| 权威校验 | `--verify` ✓ |

复跑：

```bash
python3 tests/mirror_probe.py                       # 各源体检（含 BMCLAPI 覆盖范围实测）
MODMATCH_CF_MIRRORS="cf-api,cf-api-post,bmclapi,mr-api" \
  MODMATCH_CF_KEYFILE=<keyfile> python3 tests/spotcheck_jars.py
```

---

# 第十七轮：把 deep 从"能跑"优化到"能一直开着"

上一轮把 modid 接进来之后，deep 模式的代价是几十秒到两分钟。这一轮只做一件事：**把时间砍下来，判定结果一个不改**。

## 一、三个地方在浪费时间

**1. 同一个包被下好几次。** 24 对配对里，一个热门模组可能同时出现在 5、6 对里，
原来的实现是"每对下两次"，等于把同一个 jar 拉了七八遍。改成先按 `(来源, 项目 id)` 去重，
一个项目只下一个包（缓存只保证不重复下载，省不掉的是并发里的重复请求）。

**2. 下错了对。** 原来的触发条件是"分数 ≥0.45 或标题相似 ≥0.90"。`Create:` 这种生态里，
几百对都叫 "Create: XXX"，标题相似度天然 0.9 以上，但十有八九是两个不同的东西——
为它们去下 jar 纯属浪费。收紧成：

- 分数落在 **0.45 ~ 0.92**（再有点证据就会改判的区间），或者
- 标题相似 **≥0.95**（几乎同名，多半是被别的闸门判死的，值得翻案）

0.90~0.95 那段直接跳过。这一条把 Create 生态的下载量砍掉了大半。

**3. 竞速反而更慢。** 上一轮我加了"多源竞速"，实测发现问题：`cf-api` 和 `cf-api-post`
最终都落在同一个 `forgecdn` 上，同时开两枪只是把请求量翻倍，容易吃 429。
竞速改成默认关闭（`MODMATCH_MIRROR_RACE=1` 才开），只有配了**真正独立的自建镜像**才值得开。

## 二、顺手加了"按健康度排序"

每个源的成功/失败与平均耗时记在 `~/.cache/modmatch/mirrors.json` 的 `health` 里，
下次排序时失败率高的排后面、成功的按耗时从快到慢。这样"某个镜像今天挂了"不会每次都先撞一次墙。

## 三、数字

同一台机器、同一批数据（缓存已热）：

| 主题 | 优化前 | 优化后 | 合并数 |
|---|---|---|---|
| sodium（100×100） | 6.7s | **2.8s / 4.1s（两次）** | 53（不变） |
| carpet（100×100） | 14.2s | **2.7s** | 38（不变） |
| create（100×100） | 145.2s（冷） | **14.7s / 15.6s（两次，已热）** | 49（不变） |

冷缓存仍是"下一个包 ≈3 秒 × 唯一项目数 ÷ 8 并发"，Create 那档第一次跑大约十几秒到二十秒，
之后都是秒级。判定结果三次跑完全一致——**优化没有改变任何一个判断**。

## 四、回归

| 项 | 结果 |
|---|---|
| 单测 | 161 → **164**（`test_mirror.py` +3：按健康度排序、无记录时按配置顺序、竞速默认关） |
| 三个生态 | 53 / 38 / 49，与优化前逐条一致 |
| 硬对集 | P 1.000 / R 1.000 / 误并 0 |
| 权威校验 | `--verify` ✓ |

复跑：

```bash
MODMATCH_CF_KEYFILE=<keyfile> python3 -m modmatch "create" --deep
```

---

# 第十八轮：找"特殊情况"，结果挖到 deep 的真瓶颈

上一轮把 deep 提速到"能开着"，这一轮专门去找边界情况。找到的不是一处，是五处，
而且第一处足以推翻"deep 已经够快"这个结论。

## 一、jar 下载被写死 8MB —— deep 对最热门的模组是失灵的

`fetch_bytes()` 当年是给**图标**写的，上限用的是 `MAX_IMAGE_BYTES = 8MB`。
`jar.MAX_JAR_BYTES = 40MB` 只是写在常量里，从没传到下载层。于是：

```
BudgetExceeded: Content-Length 19123767 > 8388608
→ "所有下载源都失败：cf-api / cf-api-post"
```

看起来像"网络不行"，实际是**我们自己拒收**。Create（19MB）、Create: Diesel Generators
这类大包一律下不了，而且失败不进缓存，每次 deep 都要重新撞一遍墙。

修法：`fetch_bytes(url, ..., max_bytes=None)`，jar 走 40MB、图标继续 8MB，
两条预算各管一段（`tests/test_limits.py` 三条断言钉住，防止再串）。

## 二、条目多的包下完了也判不了

`MAX_ENTRIES = 6000`（防 zip 炸弹）。Create 的 jar 有 **12 536 个条目**，
整包下下来 `parse_meta()` 直接返回空。也就是说第一处修好了，这一处还会拦住它。

## 三、于是干脆不下载整包：只读 zip 的中央目录

`jar.read_meta_range()`：

1. `Range: bytes=0-0` 拿总长（1 字节）
2. 取尾部 64KB → 找 EOCD，拿到中央目录的偏移与大小
3. 中央目录装得下就一并解析；装不下（Create 1.35MB）就按 128KB 分块读，
   凑齐元数据条目即停
4. 只取那一个条目（`fabric.mod.json` / `quilt.mod.json` / `META-INF/(neoforge.)mods.toml` / `mcmod.info`）
5. 把抽出的文本塞进内存 zip，**复用原来的 `parse_meta()`**，解析逻辑一份

实测（`python3 tests/range_speed.py`，数据在 `data/range_report.json`）：

| 项目 | 整包 | 实际读 | modid |
|---|---|---|---|
| Create | 18.2MB | **1.35MB** | `create` |
| Create: Copycats+ | 1.7MB | **0.16MB** | `copycats` |
| Create: Enchantment Industry | 1.6MB | **0.20MB** | `create_enchantment_industry` |
| AzureLib | 1.4MB | **0.15MB** | `azurelib` |
| Xaero's Minimap | 2.1MB | **0.15MB** | `xaerominimap` |
| Sodium | 1.2MB | **0.06MB** | `sodium` |
| Sodium Extra | 0.5MB | **0.06MB** | `sodium-extra` |
| Reese's Sodium Options | 0.3MB | **0.06MB** | `reeses-sodium-options` |
| Sodium Shadowy Path Blocks | 0.1MB | **0.06MB** | `sspb` |

两个坑：

- **`edge.forgecdn.net` 对 Range 请求回 404**，但正常 GET 会 302 到 `mediafilez.forgecdn.net`。
  所以失败时先跟一次 302，再对最终地址发 Range。
- **尾部必须是真尾部**。代理断流时拿到的是半截数据，EOCD 自然找不到——
  宁可判 `short-tail` 退回整包，也不能从错位的字节里"猜"出一个中央目录。

## 四、同一份数据，两次运行结果不一样

复算第十八轮时发现的：同一批 13 000 对，两个进程跑出来的判定差 4 条。
根因是**取了集合的顺序**：

```python
ka, kb = max(la, key=len), max(lb, key=len)   # 两个差异词一样长时，谁被选中看哈希种子
e = next(iter(extra))                          # 同上
```

`str` 的哈希每个进程都加盐，所以"sky ✕ takeneko"这种同长差异词，
这次比的是 `additionals`，下次可能比 `sky`，相似度结论就翻了。

改成 `max(sorted(la), key=len)` / `sorted(extra)[0]`；
`_dedupe_same_source()` 的"下载量相同留哪条"也补了 pid 兜底。

验证：`PYTHONHASHSEED=1` 与 `=9999` 两次全量跑，**13 106 对逐条一致，差异 0**。

## 五、"Additionals" 把兄弟关系判没了

`Carpet Sky Additionals ✕ Carpet Takeneko Addition` 本该是"同基座的两个附加模组"（sibling），
实际退化成模型分的 0.006~0.36。原因：两边差异词里都混着"加料标记"
（`additionals` / `addition`），而兄弟判定要拿差异词互相比"像不像"——

```
lev_ratio("additionals", "addition") = 0.727 ≥ 0.70  → 认为"差异词太像，不算兄弟" → None
```

修法：比较前先把 `ADDON_MARKERS` 从差异词里剔掉，剔完两侧都不空才用新的集合比。
结果 8 对恢复成 sibling（全部 ≤0.36 分，跨 0.55 阈值 **0 对**），`Sodium Extra ✕ Sodium Extras`
这类仍照旧不判兄弟。

## 六、同 slug 跨加载器移植：加一道兜底

`create ✕ create-fabric` 这种，身份键是**剥掉加载器词之后**才相同的。
给 1.00 有风险：合成一条会让 Forge 用户看到一个 Fabric 包。新增兜底——
同时满足"原始 slug 不同 + 加载器完全不重叠 + 作者对不上 + 简介相似 <0.80"时，
封顶 `0.79` 并标 `idkey_conflict`，交给 `--deep` 用 modid 定案（deep 会强制查这一对）。

当前数据上**触发 0 次**：更早的同名闸门（标题相同、作者为 0、简介 <0.50）已经把
`Create ✕ Create Fabric`、`Diesel Generators [Fabric] ✕ 原版` 判成"同名待确认"了。
规则留着当兜底，不为了"看起来有用"去改它们的现判。

## 七、三对真冲突的 jar 定案

| 左 | 右 | modid | 结论 |
|---|---|---|---|
| Create Fabric (tropheusj) | Create (simibubi) | `create` / `create` | **同一件**，Fabric 移植沿用了原 modid |
| Create: Diesel Generators [Fabric] | Create: Diesel Generators | `createdieselgenerators` | **同一件** |
| Create: Power Loader (Fabric) | Create: Power Loader | `create_power_loader` | **同一件** |

3/3 正确。顺带说明：靠标题/作者/简介是分不出这三对的（作者全不一样、简介措辞不同），
只有 jar 里的 modid 能定案——这也是为什么 deep 值得开着。

## 八、回归

| 项 | 结果 |
|---|---|
| 单测 | 164 → **181**（range 7 / idkey 4 / 附加标记 3 / 下载预算 3） |
| 三主题全量逐对复算 | 13 106 对，跨 0.55 阈值 **0 对** |
| 自动合并集合 | v1.9 = 134，现在 = **134**（集合完全相同） |
| 硬对集 | P 1.000 / R 1.000 / 误并 0 |
| 可复现性 | 两个不同 `PYTHONHASHSEED` → 0 差异 |
| 权威校验 | `--verify` ✓ |

复跑：

```bash
python3 tests/range_speed.py                       # 片段读取读了多少
PYTHONHASHSEED=1 python3 tests/dump_pairs.py . /tmp/a.json   # 可复现性：换种子再跑，两份比差
MODMATCH_CF_KEYFILE=<keyfile> python3 -m modmatch "create" --deep
```

---

# 第十九轮：判定点从"下载之后"挪到"下载页"（多类型 + 零下载文件指纹）

## 19.1 约束变了

前十八轮的重武器是 `--deep`：把 jar/zip 拉下来读 modid、比 className。它能定案
Create Fabric ✕ Create（两个 modid 都是 `create`），但它有个前提——**文件已经在手上**。

现在的场景是**下载页**：用户还没点下载，启动器要在列表里就把"CurseForge 的这个"
和"Modrinth 的那个"认成同一件。为了判断去拉 19 MB 的 Create 显然是错的（用户点下载
才拿到的字节，判定却先花了），而且 CF 上大量项目 `allowModDistribution=false`，直链
根本拿不到。所以：

- **主路径改为只用平台接口返回的 JSON**；
- `--deep` 降级为离线巡检/后台体检用，下载页不开。

## 19.2 零下载的证据：平台自己就报了 sha1

这是本轮最关键的发现——不需要下载，两个平台的 files 接口都直接给哈希：

| 平台 | 接口 | 字段 |
|---|---|---|
| CurseForge | `/v1/mods/{id}/files` | `fileName`、`fileLength`、`hashes[algo=1]`（就是 SHA1） |
| Modrinth | `/v2/project/{id}/version` | `files[].filename`、`size`、`hashes.sha1` |

于是新增 `modmatch/files.py`，三档结论：

| 证据 | 分数 | `decided_by` |
|---|---|---|
| sha1 有交集 | 1.00 | `file` |
| 归一文件名 + 字节数都一致 | 0.96（`FILE_SAME_BUILD`） | `file` |
| 同名但大小/哈希不同 | 不改分，记 `file_mismatch` | — |

第三档为什么不扣分：作者在两个平台各自编译一次是常态（时间戳、压缩顺序不同就会让
sha1 不同），拿它当反证会误伤大量真对。

成本：一对 2 次 JSON 请求，单侧 1–5 s，`MAX_FILE_CHECKS=8` 封顶。

实测（沙箱网络，均未下载任何文件）：

```
mod           sodium                     same_file   003c114c85ca…
mod           jei                        same_file   02e7d0f5074f…
mod           create                     same_file   07453cffbd20…
shader        complementary-reimagined   same_file   07cd8165acf2…
shader        bsl-shaders                same_file   01a25d22141a…
resourcepack  faithful-32x               same_file   0326bb647ad4…
```

6/6 一致。`iris` 在 CF 上的 slug 不是 `iris`（单侧命中），不影响——跨平台配对靠的是
搜索+模型，不靠 slug 相同。

`iris` 的真实查询里已经有两条由文件指纹定案：

```
Iris Shaders                      file  平台声明的文件指纹一致（未下载任何文件）
Iris & Oculus Flywheel Compat     file  平台声明的文件指纹一致（未下载任何文件）
Iris/Oculus & GeckoLib Compat     slug  项目标识/别名一致
Iris/Oculus Shader Folder         slug  项目标识/别名一致
```

## 19.3 范围扩大：不止模组

`PROJECT_TYPES` 注册了 7 类，`--type` 切换：

| `--type` | Modrinth | CurseForge classId |
|---|---|---|
| `mod` | mod | 6 |
| `modpack` | modpack | 4471 |
| `resourcepack` | resourcepack | 12 |
| `shader` | shader | 6552 |
| `world` | **无此类型** | 17 |
| `datapack` | datapack | 6945 |
| `plugin` | plugin | 6945 |

坑：CF 的 `classId=6945` 同时覆盖 datapack 和 plugin，只能靠返回内容再分；CF 的
`world` 在 Modrinth 没有对应类型，所以世界存档只能单平台聚合或接自建源，跨平台配对数
天然为 0（不是缺陷，是平台事实）。

## 19.4 非模组内容指纹（给离线巡检用，下载页不触发）

模组读 `modid`，其它类型没有这个。新增 `modmatch/content.py`：

| 类型 | 指纹 | 判定 |
|---|---|---|
| 材质包 / 数据包 | `pack.mcmeta` 的 description（**身份只用 description，不用 pack_format**） | 归一后相等 → same |
| 光影包 | `shaders/` 文件清单（相对路径 + 大小）的 sha1 | 签名相等 → same |
| 世界 | `level.dat`（gzip + NBT，递归找 `Data.LevelName`） | 名称相等且不是默认名 "world" |
| 整合包 | manifest / `modrinth.index.json` 里的模组文件名集合 | Jaccard ≥0.85 same、≤0.50 different |

`pack_format` 不能当身份：同一个材质包在 CF 和 Modrinth 上填的目标版本不一样，
拿它比会把真对判成不同。默认名 "world" 同理——一半的存档都叫 world。

实测：Complementary 在 CF 与 Modrinth 的光影签名同为 `shaderset:03bacfe39daaeda9`，
跨平台一致。

包结构常在外面套一层同名目录（`Sodium/pack.mcmeta`），已按 basename 匹配。

另外修了 `_cf_file` 里一个真 bug：取临时下载地址的 POST 被 `MODMATCH_CF_MIRRORS`
环境变量挡着，导致 `downloadUrl=null` 的项目（世界、部分材质包）整类读不到；
现改为无条件尝试。

## 19.5 修掉一个会误导维护者的 bug

`_DSU` 的 `kind` 记录"这个簇靠什么并起来的"。两处错：

1. `add()` 里默认写 `"hash"`——没定过的节点被当成哈希证据；
2. 合并时 `max(..., key=order.get(x, 9))`——空串的 order 是 9，比 `file`(0)、
   `slug`(1) 都大，于是**真正的证据被空串吃掉**，全部退化成 `model`。

第二个错是这轮才暴露的：文件指纹接进来后，`decided_by` 全是 `model`，一查才发现
`union()` 写进去的 `file` 立刻被空串覆盖。改成空串 order = -1（永远垫底）、`add()`
默认空串后，`decided_by` 恢复正常（见 19.2 的实际输出）。

单测顺带抓到了同一个根因（`test_raw_survives_roundtrip_in_result` 期望 `slug` 得到
`model`）。

## 19.6 回归

- 单测 181 → **210** 全绿（新增 `test_content.py` 17 条、`test_files.py` 12 条）。
- 自动合并集合：v1.9 = 134，本轮 = 134，**没有因为新证据多并或误并任何一对**——
  文件指纹在这批数据上全部是"确认已知的对"，没有制造新的合并。
- 硬对集（21 对）P/R 仍为 1.000，误并 0。

## 19.7 仍然存在的限制

- `world` 与 `modpack` 的内容指纹**只有离线单测覆盖**，沙箱网络对这两类的下载地址
  反复超时/404，没拿到一次成功的端到端实测。
- `--file-check` 默认开，一次搜索最多 8 对 × 2 次请求。下载页的单项目场景其实只需
  1 对，暂时没做"下载页/搜索页"两套开关。
- `modid` 与文件 sha1 都走确定性闸门，不参与那 9 个特征——权重文件仍是 929 字节。

---

# 第二十轮：把"一次查询花多少"变成可测数字，并按下载页收窄

## 20.1 先有度量，才谈优化

以前说"很快"全靠秒表，而沙箱网络抖动能从 4 s 跳到 16 s（同一请求）。这一轮加了
`--stats`，把**请求次数 / 下行字节 / 解压后字节**打出来：

```
· 本次查询：HTTP 6 次（重试 0），下行 125.0 KB（解压后 841.9 KB）
```

请求数是稳定指标，耗时不是。

## 20.2 gzip：下行砍到 1/6.7

`_get` 现在带 `Accept-Encoding: gzip`。Modrinth 的 `/project/{id}/version` 对大项目
是几百 KB 的 JSON，实测：

| 查询 | 下行 | 解压后 | 倍数 |
|---|---|---|---|
| iris（搜索页） | 125.0 KB | 841.9 KB | 6.7× |
| sodium（搜索页） | 54.2 KB | 369.1 KB | 6.8× |

两道闸都保留：`Content-Length` 管压缩后体积，`gunzip_capped` 管**解压后**体积
（`MAX_JSON_BYTES`），挡 gzip 炸弹。测试 `test_gzip_bomb_is_capped` 用 8MB 的
"a"×N 验证会被拒。

## 20.3 下载页模式：`--page download`

搜索列表和下载页要答的不是同一个问题：

- 搜索页：把整页并干净，值得核 8 对文件指纹；
- 下载页：只答"这条是不是对面那条"，**命中即停**，而且**强制不开 deep**
  （那里没人等 20 秒，也不该为用户还没点的下载去拉文件）。

实现：`aggregate_multi(..., page="download")` → `file_budget=2`、`file_stop_on_hit=True`、
`deep=False`。实测请求数：

| 查询 | search | download |
|---|---|---|
| iris | 6 | 4 |
| create | 6 | 4 |
| sodium | 5 | 4 |

## 20.4 早停不能悄悄降级别的结论

早停的代价是：后面的对没核文件指纹，于是从 `file 1.0` 掉回 `model 0.81`，
状态从"同一模组"变成"疑似同一模组"。这不是错（更保守），但维护者会看不懂为什么
同一批数据两种模式结论不一样。

所以早停后给未核的对打上 `file_unchecked: true`，并写日志说明省了几次请求。
`test_stop_on_hit_marks_rest_unchecked` 断言只有命中的那对没有标记。

## 20.5 一次查询里别重复问同一个项目

`files.fingerprints()` 加了进程内缓存 `_MEM`（连失败结果一起缓存）。原来 8 对里
如果有共同项目，同一个项目会被请求多次；断网时更糟——8 对各重试 2 次。现在一次
查询里每个 `(平台, 项目)` 只打一次接口，`test_mem_cache_avoids_second_request` 与
`test_error_is_cached_in_mem` 覆盖。

## 20.6 窗口不重叠 ≠ 不是同一个文件

`compare()` 原来在"两侧 sha1 集合都有值但不相交"时返回 `different_build`，理由写作
"两平台文件 sha1 完全不同"。这是**过度断言**：CF 一页只给最近 50 个文件，Modrinth
给全部版本，两个窗口本来就不一样长，不相交几乎是必然。

现在这一档改成 `window_mismatch`（"两侧文件窗口不重叠，无可比文件（不作判断）"），
只有**文件名重叠但大小不同**才算 `different_build`——那才是"各平台各自编译"的真信号。
`test_disjoint_hashes_are_not_evidence` 记录了这个口径。

（这条不改变任何分数：`different_build` 本来就不扣分，改的是别让维护者被文案误导。）

## 20.7 回归

- 单测 210 → **220** 全绿（新增 `test_page_mode.py` 10 条）。
- iris 下载页实测：首条 `file 1.0`，次条因早停仍为 `suspect 0.8115` 并带 `file_unchecked`。
- 合并集合未变；`--deep` 在下载页被强制关闭（`test_download_page_forces_budget_and_no_deep`）。

---

# 第二十一轮：增量——内容没变就不再算，变了才重算

## 21.1 问题

搜索结果每天都在变，但绝大多数条目昨天就有结论了。全量重算意味着：重新取图标、
重新跑 9 特征模型、重新核文件指纹——而这些对上一轮已经答过。

## 21.2 按"内容指纹"缓存，不按 id

`modmatch/pcache.py`：把参与打分的字段摊平成一份指纹（标题、slug、作者、简介、
modid、哈希、图标 URL、类型），任何一项变了键就变。**按 id 缓存是错的**——
改名、改简介、换图标的项目会把旧结论套到新内容上。

- 键 = `sha1(CACHE_VER + 权重指纹 + 是否用图标 + 两个条目指纹的字典序)`
- 换权重/改特征 → 权重指纹变 → 整库自动失效，不用人工清
- 命中就完全不进模型、不取图标

有一项特意**没**放进指纹：下载量。它每天都在涨，放进去等于让缓存每天全废。
改成命中的时候复核 `dl_sim`（两平台下载量比值），漂移超过 10% 才重算——
两平台是同步增长的，10% 以内不影响结论。

## 21.3 实测

| 查询 | 场景 | 耗时 | HTTP | 复用/新算 |
|---|---|---|---|---|
| iris（下载页） | 冷 | 31.5 s | 21 | 0 / 45 |
| iris（下载页） | 同参复跑 | 3.4 s | **2** | 45 / 0 |
| sodium（limit 8） | 冷 | 27.5 s | 22 | 0 / 56 |
| sodium（limit 12） | **扩量，新增 4 条** | 13.7 s | 11 | **56 / 45** |
| sodium（limit 12） | 同参复跑 | 1.9 s | **2** | 101 / 0 |

第三行是关键：把 limit 从 8 拉到 12，新增的条目只产生 45 个新对，原来的 56 对
全部复用，请求数从 22 掉到 11。复跑则只剩两次搜索请求。

## 21.4 等价性

缓存不能改变结论。同一查询分三路跑：

- 冷（有缓存但空）：算 48 对
- 热（复用）：复用 48 对
- 关缓存（`--no-pair-cache`）：算 48 对

`create` 查询三路的 `entries`（标题 / 置信度 / decided_by / 状态）**逐条一致，12 条**。

## 21.5 顺带修掉一个自检漏判

`compat.py` 的 `decided_by` 白名单没有 `file`——第十九轮加的文件指纹一直被判
"非法"，只是被塞进 warnings 里没人看。现在白名单补上，结果自检重新干净。

（这也说明自检是有效的：它确实在第十九、二十轮的输出里喊了，只是我们过滤了 stderr。）

## 21.6 回归

- 单测 220 → **233** 全绿（新增 `test_pcache.py` 13 条：指纹稳定性、下载量漂移、
  换权重失效、命中跳过模型、改名只重算涉及它的对）。
- 缓存文件 `~/.cache/modmatch/pairs-v1.json`，上限 20 万对，超了按插入顺序裁到 15 万；
  TTL 14 天；`--no-pair-cache` 关掉。
