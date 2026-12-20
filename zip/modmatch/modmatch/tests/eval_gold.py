#!/usr/bin/env python3
"""在人工核验的硬对集合上评估模型：这是唯一能测"别名 / 改名 / add-on"的地方。

评估口径与线上完全一致：先 hash，再 slug 身份，再模型打分，最后按阈值出决策。
条目按 slug 现取，结果缓存到 data/gold_items.json。

用法: python3 tests/eval_gold.py [--refresh]
"""
import json
import os
import sys
import urllib.parse

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import features as F
from modmatch.sources import (Modrinth, CurseForge, ModItem, _get, MR_API, CF_API,
                              CF_GAME_MC, CF_CLASS_MOD, _cf_key, SourceError)
from modmatch.matcher import (load_model, decide,
                              TH_AUTO, TH_SUSPECT)

HERE = os.path.dirname(os.path.abspath(__file__))
GOLD = os.path.join(HERE, "..", "train", "gold_pairs.json")
CACHE = os.path.join(HERE, "..", "data", "gold_items.json")


def _best(items, slug):
    from modmatch import normalize as N
    sc = N.canon_slug(slug)
    best, bs = None, -1.0
    for it in items:
        v = max(N.lev_ratio(sc, N.canon_slug(it.slug)), N.lev_ratio(sc, N.canon_slug(it.title)))
        if v > bs:
            best, bs = it, v
    return best


def mr_by_slug(slug):
    p = _get("%s/project/%s" % (MR_API, slug))
    return Modrinth._to_item({
        "project_id": p.get("id"), "slug": p.get("slug"), "title": p.get("title"),
        "description": p.get("description") or "", "icon_url": p.get("icon_url") or "",
        "downloads": p.get("downloads") or 0,
        "author": "",
        "categories": list(p.get("loaders") or []),
        "versions": list(p.get("game_versions") or []),
    }, "modrinth")


def mr_search(slug):
    """slug 取不到时用搜索退化为最贴的一条。"""
    if " " not in slug:
        pass
    items = Modrinth("modrinth", limit=8).fetch(slug.replace("-", " "), limit=8)
    return _best(items, slug)


def cf_by_slug(slug):
    url = "%s/mods/search?%s" % (CF_API, urllib.parse.urlencode({
        "gameId": CF_GAME_MC, "classId": CF_CLASS_MOD, "slug": slug, "pageSize": 5}))
    data = _get(url, headers={"x-api-key": _cf_key()})
    rows = data.get("data") or []
    for d in rows:
        if (d.get("slug") or "").lower() == slug.lower():
            return CurseForge._to_item(d, "curseforge")
    items = [CurseForge._to_item(d, "curseforge") for d in rows]
    if items:
        return _best(items, slug)
    return _best(CurseForge("curseforge", limit=8).fetch(slug.replace("-", " "), limit=8), slug)


def resolve(pairs, refresh=False):
    """pairs: [(mr_slug, cf_slug, label, note)]"""
    cache = {}
    if os.path.exists(CACHE) and not refresh:
        cache = json.load(open(CACHE))
    for p in pairs:
        for side, fn, slug in (("mr", mr_by_slug, p[0]), ("cf", cf_by_slug, p[1])):
            k = "%s:%s" % (side, slug)
            if k in cache:
                continue
            try:
                it = fn(slug)
            except SourceError:
                try:
                    it = mr_search(slug) if side == "mr" else _best(
                        CurseForge("curseforge", limit=8).fetch(slug.replace("-", " "), limit=8), slug)
                except SourceError as e:
                    print("  解析失败 %s (%s)" % (k, e))
                    it = None
            cache[k] = it.as_dict() if it else None
        json.dump(cache, open(CACHE, "w"), ensure_ascii=False)
    return cache


def judge(a, b, model, use_alias=True):
    """与 matcher._judge_pair 同口径的判定，返回 (是否合并, 分数, 依据)。

    这里不再自己写一套阈值逻辑 —— 之前那套和线上不一致，导致线上已经挡下的
    附加模组在评估里还显示 0.717。
    """
    s, kind, detail = decide(a, b, model=model, with_icon=True)
    if kind == "hash":
        return True, 1.0, "hash"
    if kind == "slug":
        return True, 1.0, "alias" if use_alias else "slug"
    if kind == "different":
        return False, 0.0, "闸门:%s" % (detail.get("relation") or "?")
    if s >= TH_SUSPECT:
        method = "auto" if (s >= 0.92 and (detail.get("title_sim") or 0) >= 0.80) else "suspect"
        return True, s, method
    return False, s, round(detail.get("title_sim") or 0, 3)


def main():
    gold = json.load(open(GOLD))["pairs"]
    pairs = [(p["mr"], p["cf"], p["label"], p.get("note", "")) for p in gold]
    use_alias = "--model-only" not in sys.argv
    cache = resolve(pairs, refresh="--refresh" in sys.argv)
    model = load_model()

    tp = fp = fn = tn = 0
    rows = []
    for mr_slug, cf_slug, label, note in pairs:
        a = cache.get("mr:" + mr_slug)
        b = cache.get("cf:" + cf_slug)
        if not a or not b:
            rows.append((None, mr_slug, cf_slug, label, "解析失败", 0.0, note))
            continue
        a, b = ModItem(**a), ModItem(**b)
        merged, s, kind = judge(a, b, model=model, use_alias=use_alias)
        if merged and label == 1:
            tp += 1
        elif merged and label == 0:
            fp += 1
        elif not merged and label == 1:
            fn += 1
        else:
            tn += 1
        rows.append((merged, mr_slug, cf_slug, label, kind, s, note))

    print("=== 硬对评估（%d 对：正 %d / 负 %d）===" % (len(pairs), tp + fn, fp + tn))
    for merged, m, c, label, kind, s, note in rows:
        flag = "OK " if (merged == (label == 1)) else "ERR"
        print("%s 真%d 判%s %-7s %.3f  %-42s ✕ %-38s %s"
              % (flag, label, "并" if merged else "分",
                 kind if isinstance(kind, str) else "", s,
                 m[:42], c[:38], note))
    prec = tp / max(tp + fp, 1)
    rec = tp / max(tp + fn, 1)
    print("\n精确率 %.3f (%d/%d)  召回 %.3f (%d/%d)  负例误并 %d"
          % (prec, tp, tp + fp, rec, tp, tp + fn, fp))


if __name__ == "__main__":
    main()
