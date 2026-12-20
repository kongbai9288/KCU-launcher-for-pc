#!/usr/bin/env python3
"""从已缓存的压测数据里挖难负样本，补上模型最缺的两类反例：
1. 同作者不同模组（Xaero's Minimap ✕ Xaero's World Map）
2. add-on 与本体（AnvilCraft ✕ AnvilCraft: Gravity Technology）

只从缓存里挖，不额外请求平台；标签规则写在下面，可复算。
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import features as F
from modmatch import normalize as N
from modmatch.sources import ModItem

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "data", "pairs_hardneg.jsonl")


def strip_paren(s):
    out, depth = [], 0
    for ch in s or "":
        if ch in "([【（":
            depth += 1
        elif ch in ")]】）":
            depth = max(0, depth - 1)
        elif depth == 0:
            out.append(ch)
    return "".join(out)


def load_pools():
    pools = []
    for name, key in (("stress_100.json", None), ("stress_multi.json", True)):
        p = os.path.join(HERE, "..", "data", name)
        if not os.path.exists(p):
            continue
        d = json.load(open(p))
        if key:
            for topic, v in d.items():
                pools.append(([ModItem(**x) for x in v["modrinth"]],
                              [ModItem(**x) for x in v["curseforge"]]))
        else:
            pools.append(([ModItem(**x) for x in d["modrinth"]],
                          [ModItem(**x) for x in d["curseforge"]]))
    return pools


def main():
    rows, n_author, n_addon = [], 0, 0
    seen = set()
    for mr, cf in load_pools():
        for a in mr:
            pa = F.profile(a)
            if not pa["authors"]:
                continue
            for b in cf:
                pb = F.profile(b)
                if pa["idkey"] == pb["idkey"]:
                    continue
                key = (a.slug, b.slug)
                if key in seen:
                    continue
                # 规则 1：作者相同、标题不像 -> 同作者的两个模组
                same_author = bool(pa["authors"] & pb["authors"])
                tsim = max(_jacc_tokens(pa, pb), N.lev_ratio(pa["norm_title"], pb["norm_title"]))
                rule = None
                if same_author and tsim < 0.55:
                    rule, n_author = "same_author", n_author + 1
                # 规则 2：一个标题包含另一个，且长度差 >= 8 -> add-on 与本体
                ca, cb = N.canon_slug(strip_paren(a.title)), N.canon_slug(strip_paren(b.title))
                if ca and cb and (ca in cb or cb in ca) and abs(len(ca) - len(cb)) >= 8:
                    rule, n_addon = "addon_base", n_addon + 1
                if not rule:
                    continue
                seen.add(key)
                vec, detail, _ = F.extract_profiles(pa, pb, with_icon=True)
                rows.append({"seed": "hardneg:" + rule, "label": 0, "x": vec,
                             "mr": [a.pid, a.slug], "cf": [b.pid, b.slug],
                             "icon_known": detail["_icon_known"], "rule": rule})

    with open(OUT, "w") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    print("写入 %d 条难负样本（同作者 %d / add-on %d）-> %s"
          % (len(rows), n_author, n_addon, os.path.abspath(OUT)))


def _jacc_tokens(pa, pb):
    a, b = pa["tokens"], pb["tokens"]
    return len(a & b) / len(a | b) if (a and b) else 0.0


if __name__ == "__main__":
    main()
