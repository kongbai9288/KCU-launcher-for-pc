#!/usr/bin/env python3
"""弱监督数据集构建（候选集版）。

和上一版的关键区别：不做"一个模组只留一条"的池子，而是**保留每个搜索词的
完整结果列表**，然后在同一个搜索词内部做 MR × CF 两两交叉。

理由：线上真正进入模型的就是这些候选对 —— 搜 "sodium"，CurseForge 会同时
返回 Sodium、Sodium Extra、Sodium Options API。这些"同级同族"才是难负样本，
而随机跨词交叉对会被阻塞分直接挡掉，训出来只会让指标虚高。

标签：两边 slug 归一见后完全相同 = 正样本，其余 = 负样本。
原始搜索结果缓存在 data/raw_searches.json，重跑不重复请求平台。
"""
import json
import os
import random
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import normalize as N
from modmatch import features as F
from modmatch.sources import Modrinth, CurseForge, SourceError, ModItem

SEEDS = [
    "sodium", "lithium", "iris shaders", "just enough items", "create",
    "appleskin", "cloth config", "architectury api", "kubejs", "xaeros minimap",
    "jade", "mod menu", "indium", "ferrite core", "starlight",
    "sodium extra", "betterf3", "continuity", "lambdynamiclights", "roughly enough items",
    "entity culling", "embeddium", "mouse tweaks", "wthit", "curios",
    "geckolib", "patchouli", "chunky", "worldedit", "waystones",
    "farmers delight", "twilight forest", "botania", "apotheosis", "terralith",
    "cobblemon", "modernfix", "noisium", "sodium dynamic lights",
]

HERE = os.path.dirname(os.path.abspath(__file__))
RAW = os.path.join(HERE, "..", "data", "raw_searches.json")
OUT = os.path.join(HERE, "..", "data", "pairs.jsonl")
TOPN = 5


def collect():
    if os.path.exists(RAW):
        raw = json.load(open(RAW))
        print("复用搜索结果缓存（%d 个查询）: %s" % (len(raw), os.path.abspath(RAW)))
        return raw
    mr, cf = Modrinth(limit=8), CurseForge(limit=8)
    raw = {}
    for i, q in enumerate(SEEDS, 1):
        try:
            a = [m.as_dict() for m in mr.search(q, limit=8)]
            b = [m.as_dict() for m in cf.search(q, limit=8)]
        except SourceError as e:
            print("  [%02d] %-22s skip: %s" % (i, q, e))
            continue
        raw[q] = {"mr": a, "cf": b}
        shared = len({N.canon_slug(x["slug"]) for x in a} & {N.canon_slug(x["slug"]) for x in b})
        print("  [%02d] %-22s MR=%d CF=%d 同 slug=%d" % (i, q, len(a), len(b), shared))
        time.sleep(0.2)
    os.makedirs(os.path.dirname(RAW), exist_ok=True)
    json.dump(raw, open(RAW, "w"), ensure_ascii=False)
    return raw


def main():
    random.seed(20251205)
    raw = collect()
    icon_cache = {}
    rows, npos = [], 0

    for q, v in raw.items():
        mrs = [ModItem(**d) for d in v["mr"][:TOPN]]
        cfs = [ModItem(**d) for d in v["cf"][:TOPN]]
        for a in mrs:
            sa = N.identity_key(a.slug or a.title)
            for b in cfs:
                sb = N.identity_key(b.slug or b.title)
                label = 1 if (sa and sa == sb) else 0
                vec, detail, _ = F.extract(a, b, icon_cache=icon_cache)
                rows.append({"seed": q, "label": label, "x": vec,
                             "mr": [a.pid, a.slug], "cf": [b.pid, b.slug],
                             "icon_known": detail["_icon_known"]})
                npos += label

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    known = sum(1 for x in icon_cache.values() if x is not None)
    print("\n写入 %d 条候选对（正 %d / 负 %d，正样本占 %.1f%%），图标 %d/%d 张成功 -> %s"
          % (len(rows), npos, len(rows) - npos, 100.0 * npos / max(len(rows), 1),
             known, len(icon_cache), os.path.abspath(OUT)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
