#!/usr/bin/env python3
"""多主题高强度验证：5 个主题词 × 各 100+100 条，逐个审计。

每个主题独立评估：
- 合并数、其中"模型判定"（slug 不同）多少对
- 疑似错并（标题规范化后相似度 < 0.5）逐条列出
- 未合并侧的最高分（漏配风险）
- 耗时
结果缓存到 data/stress_multi.json，可复算。
"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import normalize as N
from modmatch.sources import ModItem
from modmatch.matcher import aggregate_multi, load_model, match_pairs

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, "..", "data", "stress_multi.json")
TOPICS = ["optimization", "library", "adventure", "technology", "storage"]


def strip_paren(s):
    """去掉括号里的加载器说明再比标题，避免 "(Fabric/Forge)" 拉低相似度。"""
    out, depth = [], 0
    for ch in s:
        if ch in "([【（":
            depth += 1
        elif ch in ")]】）":
            depth = max(0, depth - 1)
        elif depth == 0:
            out.append(ch)
    return "".join(out)


def title_sim(a, b):
    return max(N.lev_ratio(N.canon_slug(strip_paren(a)), N.canon_slug(strip_paren(b))),
               N.lev_ratio(N.canon_slug(a), N.canon_slug(b)))


def load_or_fetch(topic):
    cache = json.load(open(CACHE)) if os.path.exists(CACHE) else {}
    if topic in cache:
        d = cache[topic]
        return [ModItem(**x) for x in d["modrinth"]], [ModItem(**x) for x in d["curseforge"]], cache
    raise SystemExit("缓存里没有 %r，先用 --fetch 采集" % topic)


def main():
    fetch = "--fetch" in sys.argv
    cache = json.load(open(CACHE)) if os.path.exists(CACHE) else {}

    if fetch:
        for t in TOPICS:
            if t in cache:
                continue
            print("采集 %r ..." % t, flush=True)
            mr = _fetch_mr(t)
            cf = _fetch_cf(t)
            cache[t] = {"modrinth": [m.as_dict() for m in mr],
                        "curseforge": [c.as_dict() for c in cf]}
            json.dump(cache, open(CACHE, "w"), ensure_ascii=False)
        print("采集完成：%d 个主题" % len(cache))

    model = load_model()
    summary = []
    for t in TOPICS:
        if t not in cache:
            continue
        d = cache[t]
        mr = [ModItem(**x) for x in d["modrinth"]]
        cf = [ModItem(**x) for x in d["curseforge"]]
        t0 = time.time()
        entries = aggregate_multi({"modrinth": mr, "curseforge": cf}, model=model, with_icon=True)
        dt = time.time() - t0
        multi = [e for e in entries if len(e["sources"]) > 1]
        model_made = [e for e in multi if e["evidence"] and e["evidence"][0]["feature"] in ("title_sim", "author_same_title")]
        suspect = []
        for e in multi:
            ts = [title_sim(e["sources"][0]["title"], s["title"]) for s in e["sources"][1:]]
            if ts and min(ts) < 0.5:
                suspect.append((round(min(ts), 2), [s["title"] for s in e["sources"]],
                                [s["slug"] for s in e["sources"]]))

        used = {(x["source"], x["id"]) for e in multi for x in e["sources"]}
        left_mr = [m for m in mr if ("modrinth", m.pid) not in used]
        left_cf = [c for c in cf if ("curseforge", c.pid) not in used]
        cands = match_pairs(left_mr, left_cf, model=model, with_icon=False)
        top_left = cands[0]["score"] if cands else 0.0

        summary.append({"topic": t, "mr": len(mr), "cf": len(cf),
                        "clusters": len(entries), "merged": len(multi),
                        "model_made": len(model_made), "suspect": len(suspect),
                        "max_leftover_score": round(top_left, 3), "sec": round(dt, 3)})

        print("\n### %s（MR %d / CF %d）耗时 %.2fs" % (t, len(mr), len(cf), dt))
        print("  合并 %d 对，其中模型判定（slug 不同）%d 对；疑似错并 %d 条；未合并侧最高分 %.3f"
              % (len(multi), len(model_made), len(suspect), top_left))
        for e in model_made:
            print("   · [%.2f] %s" % (e["confidence"],
                                      " ✕ ".join("%s(%s)" % (s["title"][:32], s["slug"]) for s in e["sources"])))
        for s in suspect:
            print("   ? 需复核 %.2f  %s" % (s[0], " | ".join(t[:40] for t in s[1])))
        for c in cands[:3]:
            if c["score"] >= 0.30:
                print("   ! 漏配候选 %.3f %s | %s" % (c["score"], c["a"].title[:32], c["b"].title[:32]))

    print("\n=== 汇总表 ===")
    print("%-14s %5s %5s %8s %7s %9s %7s %8s" % ("主题", "MR", "CF", "合并", "模型判定", "疑似错并", "漏配峰", "耗时s"))
    for s in summary:
        print("%-14s %5d %5d %8d %7d %9d %7.3f %8.2f" % (
            s["topic"], s["mr"], s["cf"], s["merged"], s["model_made"],
            s["suspect"], s["max_leftover_score"], s["sec"]))
    tot_merged = sum(s["merged"] for s in summary)
    tot_model = sum(s["model_made"] for s in summary)
    tot_sus = sum(s["suspect"] for s in summary)
    print("合计：合并 %d 对（模型判定 %d 对），疑似错并 %d 条" % (tot_merged, tot_model, tot_sus))
    json.dump(summary, open(os.path.join(HERE, "..", "data", "stress_multi_report.json"), "w"),
              ensure_ascii=False, indent=1)


def _fetch_mr(q):
    import urllib.parse
    from modmatch.sources import _get, MR_API, Modrinth
    facets = json.dumps([["project_type:mod"]])
    url = "%s/search?%s" % (MR_API, urllib.parse.urlencode(
        {"query": q, "limit": 100, "facets": facets, "index": "relevance"}))
    return [Modrinth._to_item(h, "modrinth") for h in _get(url).get("hits", [])]


def _fetch_cf(q):
    import urllib.parse
    from modmatch.sources import _get, CF_API, CF_GAME_MC, CF_CLASS_MOD, CurseForge, _cf_key
    out = []
    for page in range(2):
        url = "%s/mods/search?%s" % (CF_API, urllib.parse.urlencode(
            {"gameId": CF_GAME_MC, "classId": CF_CLASS_MOD, "searchFilter": q,
             "pageSize": 50, "index": page * 50, "sortField": 2, "sortOrder": "desc"}))
        out += [CurseForge._to_item(d, "curseforge") for d in _get(url, headers={"x-api-key": _cf_key()}).get("data", [])]
    return out[:100]


if __name__ == "__main__":
    main()
