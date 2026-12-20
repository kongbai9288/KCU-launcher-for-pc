#!/usr/bin/env python3
"""评估：把"同生态"的分数下压，到底有没有用。

标签来自 jar 抽检（modid 相同 = 真同一件；modid 不同 = 真不是），
只对有标签的对算，避免拿"没有标准答案"的分数空谈。
"""
import json
import os
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import normalize as N
from modmatch.features import GENERIC_TOKENS
from modmatch.matcher import load_model, match_pairs
from modmatch.sources import ModItem

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "..", "data")
KEYS = ("pid", "slug", "title", "authors", "description", "icon_url", "downloads",
        "loaders", "mc_versions", "categories", "modid", "url", "hashes")


def mk(src, r):
    return ModItem(source=src, **{k: r.get(k) for k in KEYS})


def load_topic(name):
    if name == "create":
        d = json.load(open(os.path.join(DATA, "stress_create.json"), encoding="utf-8"))
    else:
        d = json.load(open(os.path.join(DATA, "stress_sodium.json"), encoding="utf-8"))[name]
    return [mk("modrinth", r) for r in d["modrinth"]], [mk("curseforge", r) for r in d["curseforge"]]


def ecosystem_tokens(items, min_df=0.12):
    """在高频标题词里找"生态词"：至少 12% 的标题都有它，且不是通用词。"""
    df = Counter()
    for it in items:
        for w in {N.canon_slug(x) for x in N.slug_words(it.title)}:
            if len(w) >= 4 and w not in GENERIC_TOKENS:
                df[w] += 1
    n = max(1, len(items))
    return {w for w, c in df.items() if c / n >= min_df}


def eco_share(a, b, eco):
    if not eco:
        return 0.0
    ta = {N.canon_slug(x) for x in N.slug_words(a.title)}
    tb = {N.canon_slug(x) for x in N.slug_words(b.title)}
    both = (ta & tb) & eco
    if not both:
        return 0.0
    # 生态词在两边标题里的占比越大，越"只是同一个生态"
    return len(both) / max(1, min(len(ta), len(tb)))


def main():
    model = load_model()
    labels = json.load(open(os.path.join(DATA, "spotcheck_jars.json"), encoding="utf-8"))
    lab = {}
    for r in labels:
        if r["verdict"] not in ("same", "different"):
            continue
        for s in ("a", "b"):
            pass
        lab[(r["a"]["slug"], r["b"]["slug"])] = 1 if r["verdict"] == "same" else 0

    rows = []
    for topic in ("sodium", "carpet", "create"):
        mr, cf = load_topic(topic)
        eco = ecosystem_tokens(mr + cf)
        for c in match_pairs(mr, cf, model=model, with_icon=False):
            key = (c["a"].slug, c["b"].slug)
            if key not in lab and (key[1], key[0]) not in lab:
                continue
            y = lab.get(key, lab.get((key[1], key[0])))
            d = c.get("detail") or {}
            rows.append({"topic": topic, "a": c["a"].title, "b": c["b"].title,
                         "y": y, "score": c["score"], "kind": c["kind"],
                         "tsim": d.get("title_sim"), "dsim": d.get("desc_sim"),
                         "asim": d.get("author_sim"),
                         "eco": round(eco_share(c["a"], c["b"], eco), 3),
                         "eco_tokens": sorted({N.canon_slug(x) for x in N.slug_words(c["a"].title)}
                                              & {N.canon_slug(x) for x in N.slug_words(c["b"].title)} & eco)})

    rows.sort(key=lambda r: -r["score"])
    print("有标签的对：%d（真 %d / 假 %d）"
          % (len(rows), sum(r["y"] for r in rows), sum(1 - r["y"] for r in rows)))
    print("\n分数分布（真/假）：")
    for lo, hi in ((0, .3), (.3, .45), (.45, .55), (.55, .8), (.8, .92), (.92, 1.01)):
        t = [r for r in rows if lo <= r["score"] < hi]
        print("  %.2f~%.2f  %3d 对  真 %2d / 假 %2d  (生态词对占 %d)"
              % (lo, hi, len(t), sum(r["y"] for r in t), sum(1 - r["y"] for r in t),
                 sum(1 for r in t if r["eco"] > 0)))

    def evaluate(lam):
        tp = fp = fn = tn = 0
        for r in rows:
            if r["kind"] in ("hash", "modid", "slug"):
                s = r["score"]
            else:
                s = max(0.0, r["score"] - lam * r["eco"])
            pred = s >= 0.80
            if pred and r["y"]:
                tp += 1
            elif pred and not r["y"]:
                fp += 1
            elif not pred and r["y"]:
                fn += 1
            else:
                tn += 1
        p = tp / (tp + fp) if tp + fp else 1.0
        rc = tp / (tp + fn) if tp + fn else 1.0
        return p, rc, fp, fn

    print("\n下压系数 λ 的影响（阈值仍 0.80）：")
    print("  λ     精确率  召回率  误并  漏并")
    for lam in (0.0, 0.02, 0.04, 0.06, 0.08, 0.10, 0.15):
        p, rc, fp, fn = evaluate(lam)
        print("  %.2f   %.3f   %.3f   %2d   %2d" % (lam, p, rc, fp, fn))

    print("\n生态词对（两边标题共有的生态词）明细：")
    for r in rows:
        if r["eco"] > 0:
            print("  %.2f %s eco=%.2f 真=%d %-30s ✕ %-30s"
                  % (r["score"], "+".join(r["eco_tokens"])[:12], r["eco"], r["y"],
                     r["a"][:30], r["b"][:30]))
    json.dump(rows, open(os.path.join(DATA, "eco_penalty_eval.json"), "w"),
              ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
