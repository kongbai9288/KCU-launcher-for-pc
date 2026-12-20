#!/usr/bin/env python3
"""钠生态 + 地毯生态专项：关键词检索 100+100，逐簇审计。

关注点：这一类社区里"同名不同物 / 同一作者拆出来的兄弟模组 / 中文名与英文名混用"极多，
是最容易出误并的一档。四个查询词：sodium / 钠 / carpet / 地毯。
"""
import json
import os
import sys
import time
import urllib.parse

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import normalize as N
from modmatch.matcher import aggregate_multi, load_model, match_pairs
from modmatch.sources import (CF_API, CF_CLASS_MOD, CF_GAME_MC, MR_API, CurseForge,
                              ModItem, Modrinth, _cf_key, _get)

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, "..", "data", "stress_sodium.json")
TOPICS = ["sodium", "钠", "carpet", "地毯"]


def fetch(topic):
    facets = json.dumps([["project_type:mod"]])
    url = "%s/search?%s" % (MR_API, urllib.parse.urlencode(
        {"query": topic, "limit": 100, "facets": facets, "index": "relevance"}))
    mr = [Modrinth._to_item(h, "modrinth") for h in _get(url).get("hits", [])]

    cf, seen = [], set()
    off = 0
    while len(cf) < 100 and off < 400:
        u = "%s/mods/search?%s" % (CF_API, urllib.parse.urlencode(
            {"gameId": CF_GAME_MC, "classId": CF_CLASS_MOD, "searchFilter": topic,
             "pageSize": 50, "index": off, "sortField": 2, "sortOrder": "desc"}))
        data = _get(u, headers={"x-api-key": _cf_key()}).get("data", [])
        if not data:
            break
        for d in data:
            if str(d.get("id")) in seen:
                continue
            seen.add(str(d.get("id")))
            cf.append(CurseForge._to_item(d, "curseforge"))
        off += 50
    return mr[:100], cf[:100]


def main():
    if "--fetch" in sys.argv or not os.path.exists(CACHE):
        cache = {}
        for t in TOPICS:
            mr, cf = fetch(t)
            cache[t] = {"modrinth": [x.as_dict() for x in mr],
                        "curseforge": [x.as_dict() for x in cf]}
            print("采集 %-8s MR %d / CF %d" % (t, len(mr), len(cf)), flush=True)
            json.dump(cache, open(CACHE, "w"), ensure_ascii=False)
    cache = json.load(open(CACHE, encoding="utf-8"))
    model = load_model()

    out = {}
    for t in TOPICS:
        d = cache[t]
        mr = [ModItem(**x) for x in d["modrinth"]]
        cf = [ModItem(**x) for x in d["curseforge"]]
        t0 = time.time()
        entries = aggregate_multi({"modrinth": mr, "curseforge": cf}, model=model, with_icon=True)
        sec = round(time.time() - t0, 3)
        multi = [e for e in entries if len(e["sources"]) > 1]
        used = {(s["source"], s["id"]) for e in multi for s in e["sources"]}
        left_mr = [m for m in mr if ("modrinth", m.pid) not in used]
        left_cf = [c for c in cf if ("curseforge", c.pid) not in used]
        left = match_pairs(left_mr, left_cf, model=model, with_icon=False)

        print("\n### %s  MR %d / CF %d   耗时 %.2fs   合并 %d 簇"
              % (t, len(mr), len(cf), sec, len(multi)))
        rows = []
        for e in multi:
            ev = (e.get("evidence") or [{}])[0]
            auth = ["%s:%s" % (s["source"][:2], ",".join(s.get("authors") or [])[:28])
                    for s in e["sources"]]
            same_auth = len({(s.get("authors") or [""])[0].lower() for s in e["sources"]}) == 1
            rows.append({"conf": round(e["confidence"], 3), "kind": e["kind"],
                         "decided_by": e.get("decided_by"),
                         "titles": [s["title"] for s in e["sources"]],
                         "slugs": [s["slug"] for s in e["sources"]],
                         "authors": [s.get("authors") or [] for s in e["sources"]],
                         "same_author": same_auth,
                         "feature": ev.get("feature"), "tsim": ev.get("title_sim")})
            print("   [%.2f/%s/%s] %s" % (e["confidence"], e["kind"], e.get("decided_by"),
                                          "  ✕  ".join("%s(%s)" % (s["title"][:30], s["slug"])
                                                      for s in e["sources"])))
            print("        作者 %s   同作者=%s   %s"
                  % (" | ".join(auth), "是" if same_auth else "否",
                     "证据 %s tsim=%s" % (ev.get("feature"), ev.get("title_sim"))))
        top = [{"score": round(c["score"], 3), "a": c["a"].title, "b": c["b"].title}
               for c in left[:5] if c["score"] >= 0.30]
        print("   未合并侧最高分 %s" % (top[:3] if top else "无 ≥0.30"))
        out[t] = {"mr": len(mr), "cf": len(cf), "sec": sec, "clusters": len(entries),
                  "merged": len(multi), "rows": rows, "leftover_top": top}

    json.dump(out, open(os.path.join(HERE, "..", "data", "stress_sodium_report.json"), "w"),
              ensure_ascii=False, indent=1)
    print("\n报告已存 data/stress_sodium_report.json")
    tot = sum(v["merged"] for v in out.values())
    print("合计合并 %d 簇（同作者 %d，不同作者 %d）"
          % (tot, sum(1 for v in out.values() for r in v["rows"] if r["same_author"]),
             sum(1 for v in out.values() for r in v["rows"] if not r["same_author"])))


if __name__ == "__main__":
    main()
