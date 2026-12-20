#!/usr/bin/env python3
"""对 100×100 压力测试结果做逐条审计。

三件事：
1. 列出全部合并簇的双边标题，供人眼核验（是否有错并）
2. 在"未合并的单来源条目"里找高分候选，暴露漏配（same mod, different slug）
3. 统计打分分布，看阈值卡在哪里
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import features as F
from modmatch import normalize as N
from modmatch.sources import ModItem
from modmatch.matcher import (aggregate_multi, load_model, match_pairs, score,
                              hash_match, TH_SUSPECT, TH_AUTO)

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, "..", "data", "stress_100.json")


def main():
    raw = json.load(open(CACHE))
    mr = [ModItem(**d) for d in raw["modrinth"]]
    cf = [ModItem(**d) for d in raw["curseforge"]]
    model = load_model()

    entries = aggregate_multi({"modrinth": mr, "curseforge": cf}, model=model, with_icon=True)
    multi = [e for e in entries if len(e["sources"]) > 1]

    print("=== 1. 全部合并对（%d 对，逐条核验）===" % len(multi))
    for i, e in enumerate(multi, 1):
        s = {x["source"]: x for x in e["sources"]}
        a, b = s.get("modrinth"), s.get("curseforge")
        if not (a and b):
            continue
        kind = e["evidence"][0]["feature"] if e["evidence"] else "?"
        print("%2d [%.2f %-13s] MR %-40s | CF %-40s" %
              (i, e["confidence"], kind, (a["title"] or "")[:40], (b["title"] or "")[:40]))
        print("     %-45s | %s" % (a["slug"], b["slug"]))

    # ---- 2. 漏配检查：只在未合并条目之间找
    used = set()
    for e in multi:
        for x in e["sources"]:
            used.add((x["source"], x["id"]))
    left_mr = [m for m in mr if ("modrinth", m.pid) not in used]
    left_cf = [c for c in cf if ("curseforge", c.pid) not in used]

    cands = match_pairs(left_mr, left_cf, model=model, with_icon=False)
    print("\n=== 2. 未合并条目之间的最高分候选（前 12，检查漏配）===")
    for c in cands[:12]:
        print("  %.3f  MR %-34s | CF %-34s" % (
            c["score"], c["a"].title[:34], c["b"].title[:34]))

    print("\n=== 3. 分数分布（未合并侧的候选对）===")
    buckets = {"<0.10": 0, "0.10-0.30": 0, "0.30-0.55": 0, "0.55-0.80": 0, ">=0.80": 0}
    for c in cands:
        s = c["score"]
        k = ("<0.10" if s < 0.10 else "0.10-0.30" if s < 0.30 else
             "0.30-0.55" if s < 0.55 else "0.55-0.80" if s < 0.80 else ">=0.80")
        buckets[k] += 1
    for k, v in buckets.items():
        print("  %-10s %d" % (k, v))

    # ---- 4. 单侧独占统计
    mr_only = [m for m in left_mr]
    cf_only = [c for c in left_cf]
    print("\n=== 4. 覆盖情况 ===")
    print("  Modrinth %d 条：已合并 %d，剩余 %d" % (len(mr), len(mr) - len(mr_only), len(mr_only)))
    print("  CurseForge %d 条：已合并 %d，剩余 %d" % (len(cf), len(cf) - len(cf_only), len(cf_only)))
    print("  合并簇 %d（多来源）" % len(multi))


if __name__ == "__main__":
    main()
