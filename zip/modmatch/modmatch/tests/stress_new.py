"""用"今天刚上架的新项目"当测试集。

为什么要这一档：热门榜里的模组都活了好几年、名字稳定、两边都有。
新上架的模组正相反 —— 下载量个位数、简介随手写、一堆人同一天传同名的不同东西，
而且真实场景里"作者今天在 Modrinth 发、明天在 CurseForge 发"就是这么发生的。
这一档既考验误并（同名不同物），也考验漏并（同物刚上传还没热度）。

用法：
    python3 tests/stress_new.py                 # 采集（有缓存就复用）+ 评测
    python3 tests/stress_new.py --refresh       # 强制重新采集
    python3 tests/stress_new.py --limit 100     # 每边取多少条

产物：
    data/stress_new_100.json     原始抓取结果（含 date_created，可离线复算）
    data/stress_new_report.json  评测结果
    data/corpus/new_YYYY-MM-DD.json  这批模组的真实文本，供以后当测试语料
"""
import json
import os
import sys
import time
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)

from modmatch import matcher as M  # noqa: E402
from modmatch import sources as S  # noqa: E402

DATA = os.path.join(ROOT, "data", "stress_new_100.json")
REPORT = os.path.join(ROOT, "data", "stress_new_report.json")
CORPUS_DIR = os.path.join(ROOT, "data", "corpus")

CF_HEADERS = {"x-api-key": None}


def cf_key():
    if CF_HEADERS["x-api-key"]:
        return CF_HEADERS["x-api-key"]
    k = S._cf_key()
    if not k:
        raise SystemExit("需要 MODMATCH_CF_KEYFILE 或 MODMATCH_CF_KEY")
    CF_HEADERS["x-api-key"] = k
    return k


def fetch_mr(n=100):
    out = []
    while len(out) < n:
        url = "%s/search?%s" % (S.MR_API, urllib.parse.urlencode({
            "limit": min(100, n - len(out)), "offset": len(out),
            "index": "newest",
            "facets": json.dumps([["project_type:mod"]])}))
        hits = S._get(url).get("hits", [])
        if not hits:
            break
        for h in hits:
            it = S.Modrinth._to_item(h, "modrinth")
            it.raw["date_created"] = h.get("date_created")
            out.append(it)
    return out[:n]


def fetch_cf(n=100):
    out, seen = [], set()
    while len(out) < n:
        # 注意：CF 的 index 实测是**条目偏移**，不是页码（用页码会重叠一半）。
        url = "%s/mods/search?%s" % (S.CF_API, urllib.parse.urlencode({
            "gameId": S.CF_GAME_MC, "classId": S.CF_CLASS_MOD,
            "pageSize": min(50, n - len(out)), "index": len(out),
            "sortField": 11, "sortOrder": "desc"}))
        data = S._get(url, headers={"x-api-key": cf_key()}).get("data", [])
        if not data:
            break
        added = 0
        for d in data:
            if str(d.get("id")) in seen:
                continue
            seen.add(str(d.get("id")))
            it = S.CurseForge._to_item(d, "curseforge")
            it.raw["date_created"] = d.get("dateCreated")
            out.append(it)
            added += 1
        if not added:
            break        # 整页都是重复（或接口不再给新数据），别死循环
    return out[:n]


def dump(items):
    return [{"pid": m.pid, "slug": m.slug, "title": m.title, "authors": m.authors,
             "description": m.description, "icon_url": m.icon_url,
             "downloads": m.downloads, "loaders": m.loaders,
             "mc_versions": m.mc_versions, "categories": m.categories,
             "url": m.url, "date_created": (m.raw or {}).get("date_created")}
            for m in items]


def load_items(rows, source):
    return [S.ModItem(source=source, pid=str(r.get("pid")), slug=r.get("slug") or "",
                      title=r.get("title") or "", authors=r.get("authors") or [],
                      description=r.get("description") or "",
                      icon_url=r.get("icon_url") or "", downloads=r.get("downloads") or 0,
                      loaders=r.get("loaders") or [], mc_versions=r.get("mc_versions") or [],
                      categories=r.get("categories") or [], url=r.get("url") or "",
                      raw=dict(r)) for r in rows]


def day(ts):
    return str(ts or "")[:10]


def fetch_mr_since(cutoff, cap=400):
    """按 newest 往下翻，直到早于 cutoff 或到 cap。用于"今天 vs 最近 N 天"的交叉测试。"""
    out, off = [], 0
    while len(out) < cap:
        url = "%s/search?%s" % (S.MR_API, urllib.parse.urlencode({
            "limit": 100, "offset": off, "index": "newest",
            "facets": json.dumps([["project_type:mod"]])}))
        hits = S._get(url).get("hits", [])
        if not hits:
            break
        stop = False
        for h in hits:
            it = S.Modrinth._to_item(h, "modrinth")
            it.raw["date_created"] = h.get("date_created")
            if day(h.get("date_created")) < cutoff:
                stop = True
                break
            out.append(it)
        off += 100
        if stop:
            break
    return out


def fetch_cf_since(cutoff, cap=400):
    out, seen, off = [], set(), 0
    while len(out) < cap and off < 2000:
        url = "%s/mods/search?%s" % (S.CF_API, urllib.parse.urlencode({
            "gameId": S.CF_GAME_MC, "classId": S.CF_CLASS_MOD,
            "pageSize": 50, "index": off, "sortField": 11, "sortOrder": "desc"}))
        data = S._get(url, headers={"x-api-key": cf_key()}).get("data", [])
        if not data:
            break
        stop = False
        for d in data:
            c = day(d.get("dateCreated"))
            if c < cutoff:
                stop = True
                break
            if str(d.get("id")) in seen:
                continue
            seen.add(str(d.get("id")))
            it = S.CurseForge._to_item(d, "curseforge")
            it.raw["date_created"] = d.get("dateCreated")
            out.append(it)
        off += 50
        if stop:
            break
    return out


def main():
    args = sys.argv[1:]
    n = 100
    if "--limit" in args:
        n = int(args[args.index("--limit") + 1])
    refresh = "--refresh" in args

    if os.path.exists(DATA) and not refresh:
        with open(DATA, encoding="utf-8") as f:
            data = json.load(f)
        print("复用缓存 %s" % os.path.basename(DATA))
    else:
        print("采集：Modrinth index=newest / CurseForge sortField=11(ReleasedDate)")
        mr, cf = fetch_mr(n), fetch_cf(n)
        data = {"fetched_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
                "modrinth": dump(mr), "curseforge": dump(cf)}
        with open(DATA, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False, indent=1)

    mr = load_items(data["modrinth"], "modrinth")
    cf = load_items(data["curseforge"], "curseforge")

    def span(items):
        ds = sorted(day((m.raw or {}).get("date_created")) for m in items if (m.raw or {}).get("date_created"))
        return (ds[0], ds[-1]) if ds else ("?", "?")
    print("Modrinth  %d 条，上架时间 %s ~ %s" % (len(mr), *span(mr)))
    print("CurseForge %d 条，上架时间 %s ~ %s" % (len(cf), *span(cf)))

    logs = []
    t0 = time.time()
    cands = M.match_pairs(mr, cf, log=logs.append)
    sec_pairs = time.time() - t0
    t1 = time.time()
    entries = M.aggregate_multi({"modrinth": mr, "curseforge": cf},
                                log=logs.append)
    sec_all = time.time() - t1

    merged = [e for e in entries if len(e["sources"]) > 1]
    suspect = [e for e in merged if e["method"] == "suspect"]

    print("\n".join("· " + l for l in logs))
    print("\n合并 %d 条：哈希/标识 %d，模型 %d，疑似 %d"
          % (len(merged), sum(1 for e in merged if e["kind"] in ("hash", "slug")),
             sum(1 for e in merged if e["kind"] == "model"), len(suspect)))
    for e in merged:
        print("  [%s %s] %s  (%s)"
              % (e["kind"], e["method"], e["title"],
                 " / ".join("%s:%s" % (s["source"], s["slug"]) for s in e["sources"])))

    # 高分歧候选：只靠模型、但没到阈值的，人工最容易漏判的就是这些
    edge = [c for c in cands if 0.55 <= c["score"] < 0.80]
    print("\n0.55~0.80 的边缘候选 %d 对" % len(edge))
    for c in edge[:10]:
        print("  %.3f  %s  ✕  %s" % (c["score"], c["a"].title, c["b"].title))

    # 语料：这批真实文本留给以后的模糊测试
    os.makedirs(CORPUS_DIR, exist_ok=True)
    today = time.strftime("%Y-%m-%d")
    corpus_path = os.path.join(CORPUS_DIR, "new_%s.json" % today)
    corpus = {"collected_at": data.get("fetched_at"),
              "how": "modrinth index=newest / curseforge sortField=11 desc",
              "count": {"modrinth": len(mr), "curseforge": len(cf)},
              "items": [{"source": m.source, "slug": m.slug, "title": m.title,
                         "authors": m.authors, "description": m.description,
                         "date_created": (m.raw or {}).get("date_created")}
                        for m in mr + cf]}
    with open(corpus_path, "w", encoding="utf-8") as f:
        json.dump(corpus, f, ensure_ascii=False, indent=1)
    print("\n语料已存 %s（%d 条真实文本，可直接当模糊测试输入）"
          % (os.path.relpath(corpus_path, ROOT), len(corpus["items"])))

    report = {}
    # ---- 交叉：今天上架的 vs 最近 N 天（新模组常常先在一边发、过几天发另一边）
    days = 7
    if "--cross-days" in args:
        days = int(args[args.index("--cross-days") + 1])
    pool_cap = 400
    if "--pool-cap" in args:
        pool_cap = int(args[args.index("--pool-cap") + 1])
    if days > 0:
        today = time.strftime("%Y-%m-%d")
        cutoff = time.strftime("%Y-%m-%d", time.gmtime(time.time() - days * 86400))
        cf_pool = fetch_cf_since(cutoff, cap=pool_cap)
        mr_pool = fetch_mr_since(cutoff, cap=pool_cap)
        print("\n交叉测试：最近 %d 天（%s 起）Modrinth %d 条 / CurseForge %d 条"
              % (days, cutoff, len(mr_pool), len(cf_pool)))
        cross = M.match_pairs(mr, cf_pool, log=lambda m: print("· " + m))
        cross2 = M.match_pairs(cf, mr_pool, log=lambda m: print("· " + m))
        auto = [c for c in cross + cross2 if c["score"] >= M.TH_SUSPECT]
        print("今天 vs 最近 %d 天：达到疑似线 %d 对" % (days, len(auto)))
        for c in sorted(auto, key=lambda x: -x["score"])[:20]:
            print("  %.3f  %-38s ✕ %-38s %s"
                  % (c["score"], c["a"].title[:38], c["b"].title[:38], c["kind"]))
        cross_pool = {"modrinth": dump(mr_pool), "curseforge": dump(cf_pool),
                      "cutoff": cutoff, "days": days}
        with open(os.path.join(ROOT, "data", "stress_new_pool.json"), "w",
                  encoding="utf-8") as f:
            json.dump(cross_pool, f, ensure_ascii=False, indent=1)
        report["cross"] = {"days": days, "mr_pool": len(mr_pool), "cf_pool": len(cf_pool),
                           "above_suspect": len(auto),
                           "pairs": [{"score": round(c["score"], 3), "kind": c["kind"],
                                      "a": c["a"].title, "b": c["b"].title} for c in auto]}

    # ---- 新上架 vs 热门池：抓"重传热门/山寨热门"，这是最容易被刷的一条路
    try:
        pop = json.load(open(os.path.join(ROOT, "data", "stress_100.json"), encoding="utf-8"))
        pop_items = []
        for x in (pop.get("modrinth", []) + pop.get("curseforge", [])):
            it = S.ModItem(source=x.get("source") or "modrinth", pid=x.get("pid") or x.get("slug"),
                           slug=x.get("slug") or "", title=x.get("title") or "",
                           authors=list(x.get("authors") or []),
                           description=x.get("description") or "",
                           icon_url=x.get("icon_url") or "", downloads=x.get("downloads") or 0,
                           loaders=list(x.get("loaders") or []),
                           mc_versions=list(x.get("mc_versions") or []),
                           categories=list(x.get("categories") or []),
                           modid=x.get("modid") or "", url=x.get("url") or "",
                           hashes=dict(x.get("hashes") or {}))
            pop_items.append(S.sanitize_item(it))
    except Exception as e:
        print("⚠ 热门池加载失败：%r" % (e,))
        pop_items = []
    if pop_items:
        hot = M.match_pairs(mr + cf, pop_items, log=lambda m: print("· " + m))
        hot_hits = [c for c in hot if c["score"] >= M.TH_SUSPECT]
        print("\n新上架 %d 条 × 热门池 %d 条：达到疑似线 %d 对"
              % (len(mr) + len(cf), len(pop_items), len(hot_hits)))
        for c in sorted(hot_hits, key=lambda x: -x["score"])[:15]:
            print("  %.3f  %-34s ✕ %-34s %s 作者 %s/%s"
                  % (c["score"], c["a"].title[:34], c["b"].title[:34], c["kind"],
                     ",".join(c["a"].authors[:1]), ",".join(c["b"].authors[:1])))
        report["new_vs_popular"] = {
            "new_items": len(mr) + len(cf), "popular": len(pop_items),
            "above_suspect": len(hot_hits),
            "pairs": [{"score": round(c["score"], 3), "kind": c["kind"],
                       "a": c["a"].title, "b": c["b"].title,
                       "a_src": c["a"].source, "b_src": c["b"].source,
                       "a_authors": c["a"].authors, "b_authors": c["b"].authors}
                      for c in hot_hits]}

    report.update({
        "fetched_at": data.get("fetched_at"),
        "counts": {"modrinth": len(mr), "curseforge": len(cf)},
        "date_range": {"modrinth": span(mr), "curseforge": span(cf)},
        "candidates": len(cands),
        "all_pairs": len(mr) * len(cf),
        "candidate_rate": round(len(cands) / max(1, len(mr) * len(cf)), 4),
        "merged": len(merged),
        "merged_by_kind": {k: sum(1 for e in merged if e["kind"] == k)
                           for k in ("hash", "slug", "model")},
        "suspect": len(suspect),
        "edge_candidates": len(edge),
        "sec_match": round(sec_pairs, 3),
        "sec_aggregate": round(sec_all, 3),
        "merged_titles": [{"title": e["title"], "kind": e["kind"],
                           "sources": ["%s:%s" % (s["source"], s["slug"]) for s in e["sources"]]}
                          for e in merged],
    })
    with open(REPORT, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=1)
    print("报告已存 %s" % os.path.relpath(REPORT, ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())
