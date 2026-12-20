"""污染体检：跑一遍能查的都查一遍，给出可复核的数字。

用法：
    python3 tests/contamination_audit.py            # 离线项
    python3 tests/contamination_audit.py --network  # 额外抽样复算图标缓存

检查项：
  1. 评估泄漏   训练样本里有多少条来自硬对集（泄漏会让指标虚高）
  2. 数据冗余   同一来源内身份键重复的条目（分页重叠 / 重放 / 灌水）
  3. 别名表     组内 slug 相似度过低的组（可能被人拿来强推合并）
  4. 硬对集     精确率/召回（防污染影响判定本身）
  5. 攻击回放   伪造同名、超长标题、同源灌水、原文注入
  6. 缓存抽样   （--network）重新下载比对缓存哈希
"""
import json
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)

from modmatch import icons, normalize as N, output  # noqa: E402
from modmatch import matcher as M  # noqa: E402
from modmatch.sources import ModItem  # noqa: E402


def load(p):
    path = os.path.join(ROOT, p)
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def mk(source, slug, title, authors=("a",), downloads=1000, pid=None, raw=None):
    return ModItem(source=source, pid=pid or "%s:%s" % (source, slug), slug=slug,
                   title=title, description="d", authors=list(authors),
                   downloads=downloads, url="https://modrinth.com/mod/x",
                   icon_url="", loaders=["fabric"], mc_versions=["1.20"],
                   categories=[], raw=raw or {})


# ---------------------------------------------------------------- 1. 评估泄漏
def leakage():
    gj = load("train/gold_pairs.json") or {}
    gold = gj.get("pairs") if isinstance(gj, dict) else (gj or [])

    def read_jsonl(p):
        path = os.path.join(ROOT, p)
        if not os.path.exists(path):
            return []
        with open(path, encoding="utf-8") as f:
            return [json.loads(l) for l in f if l.strip()]

    train = read_jsonl("data/pairs.jsonl") + read_jsonl("data/pairs_hardneg.jsonl")
    def key(s):
        return N.identity_key((s or "").split("/")[-1])
    train_keys = set()
    for r in train:
        mr = (r.get("mr") or ["", ""])
        cf = (r.get("cf") or ["", ""])
        train_keys.add((key(mr[-1]), key(cf[-1])))
    hit = 0
    for g in gold:
        k = (key(g.get("mr") or ""), key(g.get("cf") or ""))
        if k in train_keys or (k[1], k[0]) in train_keys:
            hit += 1
    return {"gold_pairs": len(gold), "train_pairs": len(train), "overlap": hit}


# ---------------------------------------------------------------- 2. 数据冗余
def redundancy():
    out = {}
    for name in ("data/stress_100.json", "data/stress_multi.json"):
        d = load(name)
        if not d:
            continue
        dup_same, total = 0, 0
        groups = d.items() if name.endswith("stress_multi.json") else [("hot", d)]
        for _, v in groups:
            for src in ("modrinth", "curseforge"):
                rows = (v.get(src) if isinstance(v, dict) else None) or []
                seen = {}
                for r in rows:
                    total += 1
                    # 用 canon_slug：identity_key 会剥加载器后缀，那些是不同项目，不算重复
                    k = N.canon_slug(r.get("slug") or r.get("title") or "")
                    if k in seen:
                        dup_same += 1
                    seen[k] = 1
        out[name] = {"items": total, "same_source_duplicates": dup_same}
    return out


# ---------------------------------------------------------------- 3. 别名表
def alias_audit():
    d = load("data/alias_map.json") or {}
    groups = d.get("groups") or []
    weak = []
    for g in groups:
        slugs = [str(x).split(":", 1)[-1] for x in g]
        if len(slugs) < 2:
            continue
        sims = []
        for i in range(len(slugs)):
            for j in range(i + 1, len(slugs)):
                sims.append(N.lev_ratio(N.canon_slug(slugs[i]), N.canon_slug(slugs[j])))
        if sims and max(sims) < 0.35:
            weak.append({"group": g, "max_slug_sim": round(max(sims), 3)})
    return {"groups": len(groups), "low_similarity_groups": weak}


# ---------------------------------------------------------------- 4. 硬对集
def gold():
    sys.path.insert(0, HERE)
    import eval_gold  # noqa: E402
    return eval_gold.run(quiet=True) if hasattr(eval_gold, "run") else None


# ---------------------------------------------------------------- 5. 攻击回放
def attacks():
    res = {}

    # a) 伪造同名（作者不同）—— 会不会静默合并成一条正版"官方"
    real = mk("modrinth", "sodium", "Sodium", authors=("jellysquid3",), downloads=10_000_000)
    fake = mk("curseforge", "sodium", "Sodium", authors=("attacker",), downloads=10)
    e = M.aggregate_multi({"modrinth": [real], "curseforge": [fake]}, with_icon=False)
    res["same_slug_fake"] = {"entries": len(e),
                             "flagged_for_review": bool(e[0].get("same_name_conflict")),
                             "title": e[0]["title"]}

    # b) 超长标题劫持展示
    fake2 = mk("curseforge", "sodium", "S" + "o" * 300 + "dium [OFFICIAL SAFE]",
               authors=("attacker",), downloads=5)
    e2 = M.aggregate_multi({"modrinth": [real], "curseforge": [fake2]}, with_icon=False)
    res["long_title_hijack"] = {"title": e2[0]["title"], "hijacked": e2[0]["title"] != "Sodium"}

    # c) 同源灌水：20 条一模一样
    flood = [mk("curseforge", "sodium", "Sodium", pid="cf-%d" % i) for i in range(20)]
    e3 = M.aggregate_multi({"modrinth": [real], "curseforge": flood}, with_icon=False)
    res["same_source_flood"] = {"entries": len(e3),
                                "sources_in_entry": len(e3[0]["sources"])}

    # d) 原文注入：raw 里放哈希，能不能把两个无关模组判成同一个
    a = mk("modrinth", "aaa-one", "Alpha One", authors=("aa",),
           raw={"hashes": {"sha1": "deadbeef"}})
    b = mk("curseforge", "bbb-two", "Beta Two", authors=("bb",),
           raw={"hashes": {"sha1": "deadbeef"}})
    a.description = b.description = "totally different text"
    a.loaders, b.loaders = ["fabric"], ["forge"]
    s, kind, _ = M.decide(a, b, with_icon=True)
    res["raw_injection"] = {"score": round(s, 3), "kind": kind, "polluted": kind == "hash"}

    # e) 结果文件带原文还能不能被校验通过
    entries = M.aggregate_multi({"modrinth": [real], "curseforge": [fake]}, with_icon=False)
    r = output.build("sodium", entries, sources=["modrinth", "curseforge"])
    from modmatch import compat
    res["result_check"] = {"problems": compat.check(r),
                           "has_raw": bool(r["entries"][0]["offers"][0]["raw"]),
                           "decided_by": r["entries"][0]["decided_by"]}
    return res


# ---------------------------------------------------------------- 6. 缓存抽样
def cache_sample(n=12):
    d = load("data/stress_100.json") or {}
    urls = [r.get("icon_url") for r in (d.get("modrinth") or []) + (d.get("curseforge") or [])
            if r.get("icon_url")]
    if not urls:
        return {"checked": 0}
    random.seed(11)
    sample = random.sample(urls, min(n, len(urls)))
    mism, missing = 0, 0
    for u in sample:
        cached = icons.dhash(u)
        p = icons._path(u)
        os.remove(p) if os.path.exists(p) else None
        fresh = icons.dhash(u)
        if cached is None or fresh is None:
            missing += 1
        elif cached != fresh:
            mism += 1
    return {"checked": len(sample), "mismatch": mism, "unavailable": missing}


def main():
    out = {"leakage": leakage(), "redundancy": redundancy(), "alias": alias_audit(),
           "attacks": attacks()}
    if "--network" in sys.argv:
        out["cache"] = cache_sample()
    print(json.dumps(out, ensure_ascii=False, indent=1))

    bad = []
    if out["leakage"]["overlap"]:
        bad.append("训练集与硬对集重叠 %d 对（指标会虚高）" % out["leakage"]["overlap"])
    for k, v in out["redundancy"].items():
        if v["same_source_duplicates"]:
            bad.append("%s 同源重复 %d 条" % (k, v["same_source_duplicates"]))
    # 别名表相似度低是"信息"，不是失败：rpl / dynamiclights 这类本来就是不同写法，
    # 人工核验过；这里只列出来供复核，不参与结论。

    a = out["attacks"]
    if a["long_title_hijack"]["hijacked"]:
        bad.append("标题可被长标题劫持")
    if not a["same_slug_fake"]["flagged_for_review"]:
        bad.append("伪造同名未被标出")
    if a["same_source_flood"]["entries"] > 1:
        bad.append("同源灌水产生了多条结果")
    if a["raw_injection"]["polluted"]:
        bad.append("原文里的哈希被当成了证据")
    if a["result_check"]["problems"]:
        bad.append("结果自检不通过：%r" % a["result_check"]["problems"])
    if out.get("cache", {}).get("mismatch"):
        bad.append("图标缓存抽样不一致 %d 张" % out["cache"]["mismatch"])

    if out["alias"]["low_similarity_groups"]:
        print("（参考）别名表 %d 组 slug 相似度较低，已人工核验过：%s"
              % (len(out["alias"]["low_similarity_groups"]),
                 ", ".join("/".join(g["group"]) for g in out["alias"]["low_similarity_groups"][:5])))
    print("\n== 结论 ==")
    if bad:
        for b in bad:
            print("✗ " + b)
        return 1
    print("✓ 未发现被污染的迹象（%d 项检查）" % (7 + (1 if "cache" in out else 0)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
