# 暴力测试第 2 项：脏输入 + 旧格式兼容

两件事一起测，因为它们其实是同一个问题：**输入或接口变脏时，这个模型会不会崩、会不会瞎合并、会不会读错。**

- 数据：`data/stress_100.json`（Modrinth 热门榜 100 条 + CurseForge 热门榜 100 条），离线可复算。
- 脚本：`tests/fuzz_robust.py`（脏输入）、`tests/test_compat.py`（v1 兼容，17 个单测）。
- 复现：`python3 tests/fuzz_robust.py --json`、`python3 -m unittest tests.test_compat -v`。

---

## 一、随机 / 恶意文本输入

26 类脏数据，每类都做两件事：× 200 条真实热门模组（会不会被误并进来）、以及两边同时喂同一条（会不会崩）。

| 类别 | 样本 |
|---|---|
| 空值 | `""`、纯空白、纯标点 |
| 编码陷阱 | 零宽字符包裹的 `Sodium`、组合附加符、RTL、NUL 与控制字符 |
| 极端长度 | 20 万字符、5000 字符仅差 1 字符 |
| 无语言结构 | 随机拉丁串、纯数字、单字符 |
| 通用名 | `API`、`Library`、`1.20.1`、`Fabric`、`Mods` |
| 注入样本 | `'; DROP TABLE mods;--`、`<script>`、`${jndi:ldap://...}`、`%s%s%n` |

### 结果

| 指标 | 修复前 | 修复后 |
|---|---|---|
| 抛异常 | 0 | 0 |
| 脏输入 × 热门被**自动合并** | 0 | 0 |
| 通用词互撞自动合并（190 组） | 2（`Mod✕Mods` 0.891、`Forge✕NeoForge` 0.801） | 0 |
| 热门池随机不同名配对（20000 组）误报 ≥0.55 | 14（核验后全为真阳性：`[Neo/Forge]` 后缀） | 0 |
| 两条 5000 字标题打分耗时 | **3.945 s** | **0.000 s** |
| 单对最慢 | 129 ms（20 万字符） | 84 ms |

随机配对那 14 条我逐条看了：`YUNG's API` ✕ `YUNG's API (Forge/NeoForge)`、`Iceberg` ✕ `Iceberg [Neo/Forge]`、
`FerriteCore` ✕ `FerriteCore ((Neo)Forge)` —— 全部是同一模组的平台差异标题，**误报率 0/20000**。
所以统计口径改成：排除同名与同身份键之后再算。

### 修掉的三个真实缺陷

**1. 编辑距离是 O(n·m)，脏数据能把它拖成秒级卡顿。**
两条 5000 字、只差最后一个字符的"标题"，归一化编辑距离要跑 2500 万次 ≈ 3.9 秒。
启动器一次拉 100 条 × 100 条，只要有一条脏数据就够卡住 UI。
`normalize.lev_ratio` 加了 `MAX_DP = 256`：超长文本只比前缀，前缀不像直接判 0。

**2. 通用名可以撑起自动合并。**
`Mod` ✕ `Mods` 拿 0.891、`Forge` ✕ `NeoForge` 拿 0.801，都过了 0.80 的自动合并线。
但这三个标题在热门榜里都可能真实存在，而且**是两个不同的项目**。
`features.GENERIC_TOKENS` + `matcher.generic_guard`：两边标题去掉 `api/library/core/forge/neoforge/utils/...`
之后一个身份词都不剩时，分数封顶 0.54（低于 suspect 线 0.55），永不自动合并。

**3. 长字段没有上限。**
20 万字符的标题/简介会进 `norm()`、3-gram、dHash 缓存键。现在标题截断到 512 字符、简介 4000 字符。

### 仍然存在、但可以接受的行为

- **同一 slug 的脏条目会合并**：`punct`、`inject0`、`latin1_random` 这类两边 slug 完全一致时仍给 1.00。
  这是设计选择 —— 平台双方都用同一个 slug，视为同一项目是合理的；哈希与 slug 两级不参与通用名封顶。
- **零宽字符包裹的真名会进 `suspect`**：`​​Sodium​​` 归一化后就是 `sodium`，拿 0.585，需要用户点确认。宁可多一步。
- **多语言标题仍是空白**：中文译名（`钠` ✕ `Sodium`）两边词集完全不相交，直接进单平台。这是已知边界，不是 bug。

---

## 二、v1 模板兼容

v1 的结果长这样（没有 `schema`，用 `method`，没有 `offers/actions/status_text`）：

```
 1. [已合并 0.99] Sodium
    来源 modrinth:sodium + curseforge:sodium
    依据 slug_sim=1.00, title_sim=1.00, author_sim=1.00
```

### 新增 `modmatch/compat.py`

| 函数 | 作用 |
|---|---|
| `detect(obj)` | 认版本：`modmatch.result/1` 或 `legacy/v1`（靠 `entries/items/results` 键推断） |
| `upgrade(obj)` | v1 → 当前结构：`method`→`status`、补 `offers/primary/actions`、`slug_sim`→`slug_identity` 并补中文 label |
| `load(raw)` | 接受 dict / JSON 字符串 / bytes |
| `check(result)` | 结构自检：`single` 不许有多个来源、`primary` 必须是 `offers[0]`、`actions` 三个键必须齐、`source_count` 必须等于长度 |
| `UnsupportedSchema` | 遇到 `modmatch.result/2` **报错**，而不是按 1.x 硬读 |

CLI 也接上了：

```bash
python3 -m modmatch --upgrade old.json     # 旧结果转成当前格式
python3 -m modmatch --check old.json       # 只自检，有问题非零退出
```

### 17 个单测覆盖的行为

1. v1 能被识别、能升级、`merged/single` 映射正确、`primary` 按下载量选、单来源 `offers` 长度 1。
2. **幂等**：升级后的结果再读一遍，结果完全一致、无提示。
3. 兼容 v1 的三种容器键：`entries` / `items` / `results`。
4. 未知 `method` → 降级 `single` 并给出提示（不静默丢弃）。
5. 没有 `sources` 的条目 → 补 `unknown` 来源并提示，不让启动器拿到空数组崩掉。
6. `modmatch.result/2`、`{"hello":1}`、`[1,2,3]` → 全部抛 `UnsupportedSchema`。
7. 当前 `output.build()` 的真实输出 → `compat.check()` 零问题、序列化再读回完全一致。

### 关键结论：**文本不能当接口**

第 18 个测试专门证明这件事：拿 v1 的正则 `\[(已合并|疑似|单独) (\d\.\d+)\]` 去解析现在的文本输出，**读到 0 条**。
因为现在渲染成 `● 已合并    1.00  Sodium`。

如果启动器是靠正则爬文本的，这次升级就是一次静默失效 —— 不报错、不崩，只是所有条目都变"没有"。
所以文本只能给人看，机器一律读 `--format json` + `schema` 字段，认不出主版本就明确报错。
这条现在是测试钉住的，不是文档里的一句劝告。

---

## 三、现在的工程底线

| 底线 | 状态 |
|---|---|
| 任意脏输入不抛异常 | ✅ 26 类 × 200 条热门全过 |
| 脏输入不会把真实结果并进来 | ✅ 0 例 |
| 通用名永不自动合并 | ✅ 190 组通用词互撞 0 例 |
| 单对耗时有上界 | ✅ 最慢 84 ms（20 万字符），常规 < 1 ms |
| 旧格式可读、可迁移 | ✅ v1 → v2 幂等，17 个单测 |
| 未来格式不误读 | ✅ 主版本不认识就抛错 |
| 自己吐出的结果自检 | ✅ 每次 `run()` 都过 `compat.check()`，线上实跑零问题 |

线上实跑（`sodium`，Modrinth 8 + CurseForge 8）：合并后 9 条，6 条 `merged`、1 条 `suspect`、2 条 `single`，
`--check` 零问题。`Sodium/Embeddium Extras` 落在 0.92 `suspect` 而不是自动合并，正是上一轮加的
"模型判定要 `score≥0.92 且 title_sim≥0.80`"护栏在生效（它的 `title_sim` 只有 0.67）。
