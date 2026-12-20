# 输出格式说明（`modmatch.result/1`）

给启动器/网站用的稳定结构。CLI：`python3 -m modmatch "sodium" --format json|md|text`。

## 设计要点

1. **带版本号**：`"schema": "modmatch.result/1"`。加字段升次版本，删改字段升主版本；
   前端遇到不认识的版本应拒绝解析，而不是静默读错字段。
2. **`entries` 是权威数据**，`offers` 是"这条模组在哪些平台能下"。单来源条目也有
   `offers`（长度 1），前端不用写两套渲染分支。
3. **状态只有三个**：`merged` / `suspect` / `single`。`suspect` 必须能被用户拆开，
   所以带 `actions.can_split`。
4. **可解释**：`evidence` 只给贡献最大的 3 个特征，且自带中文 `label`，
   前端不需要维护"特征名 → 文案"的映射表。
5. **字段可为 null 但不可缺失**：`url` / `icon_url` 取不到就是 `null`，保证反序列化稳定。

## 完整结构

```json
{
  "schema": "modmatch.result/1",
  "generated_at": "2025-12-05T07:52:10+0800",
  "query": "sodium",
  "sources": [
    {"id": "modrinth", "source": "Modrinth",  "count": 8, "status": "ok"},
    {"id": "curseforge", "source": "CurseForge", "count": 8, "status": "ok"},
    {"id": "kbs", "source": "KBS 服务器", "count": 0, "status": "error"}
  ],
  "model": {"schema": "1.0-logreg", "valid": {"acc": 0.97, "precision": 0.78,
             "recall": 0.818, "f1": 0.8, "auc": 0.991}},
  "entries": [
    {
      "id": "e1",
      "title": "Sodium",
      "status": "merged",
      "status_text": "已合并",
      "confidence": 0.9912,
      "primary": {"source": "modrinth", "slug": "sodium",
                  "url": "https://modrinth.com/mod/sodium",
                  "downloads": 259697248, "icon_url": "https://cdn/x.png",
                  "id": "AANobbMI"},
      "offers": [
        {"source": "modrinth", "slug": "sodium", "url": "https://modrinth.com/mod/sodium",
         "downloads": 259697248, "icon_url": "https://cdn/x.png", "id": "AANobbMI"},
        {"source": "curseforge", "slug": "sodium",
         "url": "https://www.curseforge.com/minecraft/mc-mods/sodium",
         "downloads": 168690521, "icon_url": "https://media/y.png", "id": "394468"}
      ],
      "source_count": 2,
      "decided_by": "slug",
      "decided_by_text": "项目标识/别名一致",
      "evidence": [
        {"feature": "slug_identity", "label": "项目标识一致", "value": 1.0},
        {"feature": "icon_sim", "label": "图标相似", "value": 0.94}
      ],
      "related": [],
      "needs_review": false,
      "lookalike": [
        {"id": "e7", "reason": "疑似冒名", "extra": ["official"], "title": "Sodium Official"}
      ],
      "actions": {"can_download": true, "can_pick_source": true, "can_split": true}
    }
  ]
}
```

## 字段约定

| 字段 | 说明 |
|---|---|
| `entries[].decided_by` | 这条靠什么并起来的：`file`（平台声明的文件哈希/大小，未下载）/ `hash` / `slug`（含别名）/ `model` / `single`。维护时不用再另记"哪些是模型判的" |
| `entries[].needs_review` | 同 slug 但各来源作者对不上（抢注/改名），已合并但要人工确认；或"同名跨加载器移植"被判成 0.79 待定案（`idkey_conflict`） |
| `offers[].raw` | **平台返回的原文**（已净化、限深、限 4KB）。只用于对照，不参与任何判定 |
| `offers[].raw_meta` | 原文体积与是否被截断：`{"bytes": 1180, "truncated": false}` |
| `entries[].lookalike` | 冒名对。名字近似但作者不同，**没有合并**；前端提示"疑似冒名，请勿混用" |
| `entries[].related` | 附加模组 / 同系列模组，明确是两个模组，只提示不合并 |
| `sources[].status` | `ok` / `error`。某个来源挂了不影响其他来源，前端可单独提示 |
| `entries[].status` | `merged` 自动合并 / `suspect` 疑似同一模组 / `single` 单平台 |
| `entries[].confidence` | 合并簇的置信度，取簇内**最弱那条边**，不会因一条强边虚高 |
| `entries[].primary` | 下载量最高的那个来源，列表页直接用它渲染 |
| `offers[].downloads` | 缺失补 0，不返回 null，便于排序 |
| `evidence[].feature` | 机器可用：`slug_identity` / `alias_map` / `hash_sha1` / `title_sim` … |
| `evidence[].label` | 中文文案，直接展示，如"别名表命中" |
| `actions.can_split` | 允许用户把这条拆回两个来源 |

## 三种渲染

**text**（终端/日志，窄版）：

```
● 已合并    1.00  Sodium
        modrinth:sodium + curseforge:sodium
        项目标识一致 1.00、图标相似 0.94
○ 单平台    1.00  Sodium Shadowy Path Blocks (SSPB)
        modrinth:sodium-shadowy-path-blocks
```

**md**（贴文档/公告）：标准 Markdown 表格，来源带链接。

**json**：上面的完整结构。

## 状态判定规则（与 matcher 一致）

| 依据 | 置信度 | 状态 |
|---|---|---|
| 文件哈希一致（sha1/sha512/sha256/md5） | 1.00 | `merged` |
| 别名表命中 | 1.00 | `merged` |
| 身份键相同（去 `-fabric/-forge/-neoforge/-quilt`） | 1.00 | `merged` |
| 模型分 ≥ 0.92 且 title_sim ≥ 0.80 | 0.92~1.00 | `merged` |
| 模型分 ≥ 0.55（其余情况） | 0.55~0.92 | `suspect` |
| 模型分 < 0.55 | — | 不合并 |

护栏的原因：add-on 与本体在标题包含关系、作者、图标上都高度相似，
不加 `title_sim` 条件时 `AnvilCraft` 会把 `Gravity Technology` 并进本体。

## 兼容性

- 新增 `entries[].xxx` 字段不升主版本，前端应忽略未知字段
- `status` 只会在这三个值里扩展，新增值也会同步给 `status_text`
- 任何字段都可能为 `null`（除 `schema` / `query` / `entries`）

## related：同系列 / 附加模组（不是合并）

`entries[].related` 是**明确的两个模组之间的关联提示**，出现这个字段就说明
"它们不是同一个东西，只是一个属于另一个 / 同属一个系列"。

```json
"related": [
  {"id": "e2", "reason": "所属本体",   "title": "Sodium"},
  {"id": "e7", "reason": "同系列模组", "title": "Reese's Sodium Options"}
]
```

| reason | 含义 | 方向 |
|---|---|---|
| `附加模组` | 这条是本体，对方是它的附属 | 本体 → 附加 |
| `所属本体` | 这条是附属，对方是它依赖的本体 | 附加 → 本体 |
| `同系列模组` | 共享同一基座但互不相同 | 双向 |

规则：

- `related` 里的条目**永远各自独立成条**（`status` 只能是 `single`），不会被并进同一条。
- 每条最多 5 个关联，按"附加 > 本体 > 同系列"和标题相似度排序；完整列表在 JSON 里。
- 字段可以为空数组，但不会缺失；v1 升级上来的结果一律是空数组。

## companion.json：同作者 / 未合并的兄弟

`--companion FILE` 会额外写一份 `modmatch.companion/1`，主结果里只留指针：

```json
"companion": {"schema": "modmatch.companion/1",
              "same_author_groups": 5, "not_merged_pairs": 44,
              "name_lookalike_pairs": 1, "same_name_pairs": 0}
```

| 区块 | 内容 | 用途 |
|---|---|---|
| `same_author` | 同一作者名下 ≥2 个**不同名字**的条目 | UI 展示"该作者的其它模组"，避免用户以为系统判错 |
| `not_merged` | 被关系闸门挡下的每一对（`reason` + `same_author`） | 审核 / 申诉 / 调试 |
| `name_lookalike` | 冒名对（差异词 + 作者对不上），**未合并** | 给"这个包不是正版"的提示 |
| `same_name` | **已合并**但同 slug 的两个条目作者对不上 | 提醒人工确认是不是抢注 |

`same_author` 不会收录已经合并成一条的同名条目 —— 那本来就是同一个模组。

## 同作者同名 = 直接抬到 0.97

`author_sim == 1.0` 且 `title_sim >= 0.98` 时，置信度取 `max(score, 0.97)`，
证据名改成 `author_same_title`（"同作者同名"）。只在模型分支生效：
slug 身份键相同本来就是 1.00；关系闸门（附加模组）不受影响。

## 版本兼容

启动器读结果时请走 `modmatch.compat`，不要自己判断形状：

```python
from modmatch import compat
res, notes = compat.load(raw)        # v1（无 schema）自动升到 1.x，幂等
bad = compat.check(res)              # 结构自检，空列表表示合格
```

- `detect()` 认 `modmatch.result/1` 与 `legacy/v1`（无 schema 的旧结果，靠 `entries/items/results` 键推断）。
- 主版本更高（如 `/2`）一律抛 `UnsupportedSchema`：**宁可报错，不要按 1.x 硬读**。
- CLI：`python3 -m modmatch --upgrade old.json`、`python3 -m modmatch --check old.json`。
- 每次 `run()` 都会用 `compat.check()` 自检自己吐出的结果。


## decided_by 新增一档：`modid`

开启 `--deep` 时，会对"差一点定案"的对下载 jar、读 `fabric.mod.json` / `mods.toml`。
两侧 `modid` 有交集时该条 `decided_by = "modid"`、`decided_by_text = "jar 内 modid 一致"`，
`confidence = 1.0`；`modid` 不同则判为不同项目，不合并。
