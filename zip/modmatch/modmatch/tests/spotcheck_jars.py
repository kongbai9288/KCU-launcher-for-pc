#!/usr/bin/env python3
"""抽检：把模组 jar 拉下来，看里面的 modid，核对聚合判定对不对。

判定口径：
- 合并簇：两侧 jar 的 modid 应当有交集（same）。没有交集 = 错并。
- "同名待确认"对：modid 应当不同（different）。相同 = 该合并却没合并。
- 任一侧拿不到 modid 时记 unknown，不算对也不算错，单独列出来。
"""
import json
import os
import sys
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import jar
from modmatch.matcher import aggregate_multi, load_model
from modmatch.sources import ModItem

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "..", "data")
SRC = list


def mk(src, r):
    x = dict(r)
    x.setdefault("pid", src[:2] + ":" + r["slug"])
    return ModItem(source=src, **{k: x.get(k) for k in
                                  ("pid", "slug", "title", "authors", "description", "icon_url",
                                   "downloads", "loaders", "mc_versions", "categories",
                                   "modid", "url", "hashes")})


def main():
    topics = sys.argv[1:] or ["sodium", "carpet"]
    cached = json.load(open(os.path.join(DATA, "stress_sodium.json"), encoding="utf-8"))
    model = load_model()
    pairs = []          # (kind, topic, left_item, right_item, note)

    for t in topics:
        v = cached[t]
        mr = [mk("modrinth", r) for r in v["modrinth"]]
        cf = [mk("curseforge", r) for r in v["curseforge"]]
        by = {(m.source, m.pid): m for m in mr + cf}
        es = aggregate_multi({"modrinth": mr, "curseforge": cf}, model=model, with_icon=False)
        # 1) 已合并的簇：每簇取前两个来源
        for e in es:
            if len(e["sources"]) < 2:
                continue
            a = by.get((e["sources"][0]["source"], e["sources"][0]["id"]))
            b = by.get((e["sources"][1]["source"], e["sources"][1]["id"]))
            if a and b:
                pairs.append(("merged", t, a, b, e["method"]))
        # 2) 同名待确认（未合并）
        for e in es:
            for r in e["same_name"]:
                other = es[r["idx"]]
                a = by.get((e["sources"][0]["source"], e["sources"][0]["id"]))
                b = by.get((other["sources"][0]["source"], other["sources"][0]["id"]))
                if a and b and (a.source, a.pid) < (b.source, b.pid):
                    pairs.append(("pending", t, a, b, "同名待确认"))

    print("待抽检 %d 对（merged %d / pending %d）"
          % (len(pairs), sum(1 for p in pairs if p[0] == "merged"),
             sum(1 for p in pairs if p[0] == "pending")), flush=True)

    def work(p):
        kind, t, a, b, note = p
        ma = jar.meta_of(a.source, a.pid)
        mb = jar.meta_of(b.source, b.pid)
        vd, why = jar.verdict(ma, mb)
        return {"kind": kind, "topic": t, "note": note,
                "a": {"src": a.source, "title": a.title, "slug": a.slug, "ids": ma.get("ids"),
                      "err": ma.get("error"), "via": ma.get("via"),
                      "attempts": ma.get("attempts")},
                "b": {"src": b.source, "title": b.title, "slug": b.slug, "ids": mb.get("ids"),
                      "err": mb.get("error"), "via": mb.get("via"),
                      "attempts": mb.get("attempts")},
                "verdict": vd, "why": why}

    with ThreadPoolExecutor(max_workers=12) as ex:
        rows = list(ex.map(work, pairs))

    ok = bad = unk = 0
    print("\n== 结果 ==")
    for r in rows:
        if r["verdict"] == "unknown":
            unk += 1
            continue
        good = (r["kind"] == "merged") == (r["verdict"] == "same")
        if good:
            ok += 1
        else:
            bad += 1
            print("  ✗ %-7s %-8s %-32s ✕ %-32s  %s"
                  % (r["kind"], r["topic"], r["a"]["title"][:32], r["b"]["title"][:32], r["why"]))
    print("\n对得上 %d / 错 %d / 无法判定 %d（共 %d）" % (ok, bad, unk, len(rows)))
    for r in rows:
        if r["verdict"] == "unknown":
            print("  ? %-7s %-30s (%s) ✕ %-30s (%s)"
                  % (r["kind"], r["a"]["title"][:30], r["a"]["err"], r["b"]["title"][:30], r["b"]["err"]))
    json.dump(rows, open(os.path.join(DATA, "spotcheck_jars.json"), "w"),
              ensure_ascii=False, indent=1)
    print("明细已存 data/spotcheck_jars.json")


if __name__ == "__main__":
    main()
