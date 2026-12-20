#!/usr/bin/env python3
"""压力测试：两平台各取 100 条，做 100×100 全配对聚合，产出可核查报告。

取数方式（一次请求拿多条）：
- Modrinth: /search 单次 limit 上限 100
- CurseForge: pageSize 上限 50，翻两页拼成 100

评估口径（不依赖人工标注，可复算）：
- 可判定的召回：身份键在对方 top100 里也出现的条目 = 应当合并的对，
  看有多少真的合上了
- 精确率：只对"自动合并"的簇做标题一致性核验，列出所有需要人眼复核的低分簇
- 另外单独统计哈希级、slug 级、模型级各自贡献
"""
import json
import os
import sys
import time
import urllib.parse

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import normalize as N
from modmatch.sources import (Modrinth, CurseForge, ModItem, _get, MR_API, CF_API,
                              CF_GAME_MC, CF_CLASS_MOD, SourceError)
from modmatch.matcher import aggregate_multi, load_model, TH_AUTO, TH_SUSPECT

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, "..", "data", "stress_100.json")
OUT_JSON = os.path.join(HERE, "..", "data", "stress_report.json")
N_PER = 100


def fetch_modrinth(n=N_PER):
    facets = json.dumps([["project_type:mod"]])
    url = "%s/search?%s" % (MR_API, urllib.parse.urlencode({
        "query": "", "limit": min(n, 100), "facets": facets,
        "index": "downloads"}))
    data = _get(url)
    return [Modrinth._to_item(h, "modrinth") for h in data.get("hits", [])]


def fetch_curseforge(n=N_PER):
    out = []
    page_size = 50
    for page in range((n + page_size - 1) // page_size):
        url = "%s/mods/search?%s" % (CF_API, urllib.parse.urlencode({
            "gameId": CF_GAME_MC, "classId": CF_CLASS_MOD,
            "pageSize": page_size, "index": page * page_size,
            "sortField": 6, "sortOrder": "desc"}))
        hdr = {"x-api-key": __import__("modmatch.sources", fromlist=["_cf_key"])._cf_key()}
        data = _get(url, headers=hdr)
        out += [CurseForge._to_item(d, "curseforge") for d in data.get("data", [])]
    return out[:n]


def load_or_fetch():
    if os.path.exists(CACHE):
        raw = json.load(open(CACHE))
        print("复用缓存 %s" % os.path.abspath(CACHE))
        return ([ModItem(**d) for d in raw["modrinth"]],
                [ModItem(**d) for d in raw["curseforge"]])
    t = time.time()
    mr = fetch_modrinth()
    print("Modrinth 取到 %d 条（%.1fs）" % (len(mr), time.time() - t))
    t = time.time()
    cf = fetch_curseforge()
    print("CurseForge 取到 %d 条（%.1fs）" % (len(cf), time.time() - t))
    os.makedirs(os.path.dirname(CACHE), exist_ok=True)
    json.dump({"modrinth": [m.as_dict() for m in mr],
               "curseforge": [m.as_dict() for m in cf]},
              open(CACHE, "w"), ensure_ascii=False)
    return mr, cf


def main():
    mr, cf = load_or_fetch()
    print("\n候选池: Modrinth %d × CurseForge %d = %d 组配对"
          % (len(mr), len(cf), len(mr) * len(cf)))

    model = load_model()
    logs = []
    t = time.time()
    icon_cache = {}
    entries = aggregate_multi({"modrinth": mr, "curseforge": cf}, model=model,
                              icon_cache=icon_cache, with_icon=True, log=logs.append)
    elapsed = time.time() - t

    multi = [e for e in entries if len(e["sources"]) > 1]
    single = [e for e in entries if len(e["sources"]) == 1]
    by_method = {}
    for e in multi:
        by_method[e["method"]] = by_method.get(e["method"], 0) + 1

    # ---- 可判定的召回：身份键双方都有的条目
    mr_keys = {N.identity_key(m.slug or m.title): m for m in mr if N.identity_key(m.slug or m.title)}
    cf_keys = {N.identity_key(c.slug or c.title): c for c in cf if N.identity_key(c.slug or c.title)}
    expected = set(mr_keys) & set(cf_keys)
    merged_pairs = set()
    for e in multi:
        ids = {s["source"]: s for s in e["sources"]}
        if "modrinth" in ids and "curseforge" in ids:
            merged_pairs.add((N.identity_key(ids["modrinth"]["slug"] or ids["modrinth"]["title"]),
                              N.identity_key(ids["curseforge"]["slug"] or ids["curseforge"]["title"])))
    hit = sum(1 for k in expected if (k, k) in merged_pairs)

    # ---- 精确率核验：自动合并簇的标题一致性
    auto = [e for e in multi if e["method"] == "auto"]
    review = []
    for e in auto:
        titles = [s["title"] for s in e["sources"]]
        sim = max(N.lev_ratio(N.canon_slug(titles[0]), N.canon_slug(t)) for t in titles[1:])
        if sim < 0.45:
            review.append({"title": e["title"], "confidence": e["confidence"],
                           "sources": [{"source": s["source"], "title": s["title"],
                                        "slug": s["slug"]} for s in e["sources"]],
                           "title_sim": round(sim, 3)})

    report = {
        "pool": {"modrinth": len(mr), "curseforge": len(cf), "pairs": len(mr) * len(cf)},
        "clusters": {"total": len(entries), "multi_source": len(multi), "single": len(single)},
        "by_method": by_method,
        "recall_slug_determinable": {
            "expected": len(expected), "merged": hit,
            "recall": round(hit / max(len(expected), 1), 4)},
        "precision_audit": {"auto_clusters": len(auto), "need_review": len(review),
                            "review": review[:20]},
        "timing_sec": round(elapsed, 2),
        "icons": {"unique_urls": len(icon_cache),
                  "ok": sum(1 for v in icon_cache.values() if v is not None)},
        "logs": logs,
    }
    json.dump(report, open(OUT_JSON, "w"), ensure_ascii=False, indent=1)

    print("\n=== 汇总 ===")
    print("合并后簇: %d（多来源 %d / 单来源 %d）" % (len(entries), len(multi), len(single)))
    print("方法分布: %s" % by_method)
    print("可判定召回: %d/%d = %.1f%%" % (hit, len(expected), 100 * hit / max(len(expected), 1)))
    print("自动合并中标题明显不一致、需人工复核: %d" % len(review))
    print("耗时 %.2fs，图标 %d 张" % (elapsed, report["icons"]["ok"]))
    for m in logs:
        print("  log:", m)

    print("\n=== 全部多来源簇 ===")
    for e in multi:
        print("  [%s %.2f] %-42s %s" % (e["method"], e["confidence"], e["title"][:42],
                                        " + ".join("%s:%s" % (s["source"][:2], s["slug"]) for s in e["sources"])))
    if review:
        print("\n=== 需复核 ===")
        for r in review:
            print("  %.2f %s" % (r["title_sim"], " | ".join("%s(%s)" % (s["title"], s["slug"]) for s in r["sources"])))
    print("\n报告: %s" % os.path.abspath(OUT_JSON))


if __name__ == "__main__":
    main()
