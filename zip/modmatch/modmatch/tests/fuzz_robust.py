"""暴力测试第 2 项：随机/恶意文本输入。

目标不是"能不能合并"，而是三条工程底线：
1. 不许抛异常 —— 启动器里一条脏数据不能让整个搜索崩掉。
2. 不许自动合并 —— 垃圾输入只能进 single / suspect，不能进 auto。
3. 不许卡死 —— 单对耗时有上界（用户会一次拉 100 条，10000 对）。

用法：
    python3 tests/fuzz_robust.py            # 跑全部，打印摘要
    python3 tests/fuzz_robust.py --json     # 附机器可读结果

数据来自本地缓存（data/stress_100.json 热门榜 100×100），不联网。
"""
import json
import os
import random
import string
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch.matcher import (BLOCK_MIN, TH_AUTO, TH_SUSPECT, load_model,
                              match_pairs, score)
from modmatch import features as F
from modmatch.sources import ModItem

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def item_of(d):
    """缓存里的 dict -> ModItem（字段缺省不报错）。"""
    return ModItem(source=d.get("source") or "modrinth",
                   pid=str(d.get("pid") or d.get("id") or d.get("slug")),
                   slug=d.get("slug") or "", title=d.get("title") or "",
                   authors=list(d.get("authors") or []),
                   description=d.get("description") or "",
                   icon_url=d.get("icon_url") or "",
                   downloads=int(d.get("downloads") or 0),
                   loaders=list(d.get("loaders") or []),
                   mc_versions=list(d.get("mc_versions") or []),
                   categories=list(d.get("categories") or []),
                   modid=d.get("modid") or "", url=d.get("url") or "",
                   hashes=dict(d.get("hashes") or {}))

random.seed(20261205)

# ---------------------------------------------------------------- 垃圾语料

CJK = "我的世界模组光影优化服务器整合包性能帧数加速区块渲染材质"
EMOJI = "🔥🚀💀✨🀄️🇨🇳👨‍👩‍👧‍👦"
MARKS = "\u0301\u0308\u20dd"           # 组合附加符
ZERO = "\u200b\u200c\u200d\ufeff"      # 零宽字符
CTRL = "\x00\x01\x07\x1b\x7f"          # 控制字符
PUNCT = "!@#$%^&*()_+-=[]{}|;':\",./<>?\\`~"
RTL = "عربي עברית"
INJECT = ["'; DROP TABLE mods;--", "<script>alert(1)</script>",
          '{"a": 1}', "\\u0041", "%s%s%n", "${jndi:ldap://x/a}"]

GENERIC = ["API", "Library", "Lib", "Core", "Mod", "Mods", "Addon", "Fabric",
           "Forge", "NeoForge", "1.20.1", "Minecraft", "Mod Menu", "Config",
           "Utils", "Utilities", "Tools", "Fix", "Patch", "Compat"]


def rand_text(n, alphabet=None):
    alphabet = alphabet or (string.ascii_letters + string.digits + " -_")
    return "".join(random.choice(alphabet) for _ in range(n))


def garbage_cases():
    """(名字, title, description, slug) —— 每条都从两个平台各喂一次。"""
    big = "a" * 200000
    near = "a" * 5000 + "b"
    return [
        ("empty", "", "", ""),
        ("space", "   \t \n ", " ", " "),
        ("punct", PUNCT, PUNCT, PUNCT),
        ("cjk", CJK, CJK, CJK),
        ("emoji", EMOJI * 5, EMOJI, EMOJI),
        ("zero_width", "\u200b" * 40 + "Sodium" + "\u200b" * 40, "", ""),
        ("combining", "e" + MARKS * 20, "a" + MARKS * 20, "x"),
        ("ctrl", CTRL * 10, CTRL * 10, CTRL),
        ("rtl", RTL, RTL, RTL),
        ("digits", "1234567890" * 5, "", "1234567890"),
        ("long200k", big, big, big),
        ("near_long", near, near, near),
        ("latin1_random", rand_text(64), rand_text(200), rand_text(40)),
        ("single_char", "x", "x", "x"),
        ("generic_api", "API", "A library", "api"),
        ("generic_lib", "Library", "Common library", "library"),
        ("generic_version", "1.20.1", "Minecraft 1.20.1", "1-20-1"),
        ("generic_loader", "Fabric", "Fabric loader", "fabric"),
        ("newline_json", "a\nb\r\nc", "{\n}", "a-b"),
        ("nul_title", "Sodium\x00Extra", "desc\x00", "sodium\x00extra"),
    ] + [("inject%d" % i, s, s, s) for i, s in enumerate(INJECT)]


def mk(name, title, desc, slug, keep_empty_slug=False):
    """同一个名字造两个平台的记录，标题/简介/slug 完全一致。

    keep_empty_slug=True 时保留空 slug，用来测"空身份键"这条路径。
    """
    slug = slug if keep_empty_slug else (slug or name)
    return [
        ModItem(source="modrinth", pid="mr-" + name, slug=slug,
                title=title, authors=["tester"], description=desc,
                downloads=1000, loaders=["fabric"], mc_versions=["1.20.1"],
                categories=["optimization"], url="https://x/mr/" + name),
        ModItem(source="curseforge", pid="cf-" + name, slug=slug,
                title=title, authors=["tester"], description=desc,
                downloads=1000, loaders=["fabric"], mc_versions=["1.20.1"],
                categories=["performance"], url="https://x/cf/" + name),
    ]


def garbage_vs_popular(model, popular):
    """垃圾条目 × 真实热门模组：脏数据不许把正常结果并进来。"""
    rows = []
    for name, title, desc, slug in garbage_cases():
        g = mk(name, title, desc, slug)[0]
        t0 = time.time()
        try:
            cands = match_pairs([g], popular, model=model, with_icon=False)
            top = max([c["score"] for c in cands], default=0.0)
            hit = max(cands, key=lambda c: c["score"], default=None)
            rows.append({"case": name, "ok": True, "max_score": round(top, 4),
                         "vs": (hit["b"].title[:40] if hit else None),
                         "auto": bool(hit and top >= TH_AUTO),
                         "suspect": bool(hit and top >= TH_SUSPECT),
                         "ms": round((time.time() - t0) * 1000, 1)})
        except Exception as e:  # noqa: BLE001
            rows.append({"case": name, "ok": False, "error": "%s: %s" % (type(e).__name__, e),
                         "ms": round((time.time() - t0) * 1000, 1)})
    return rows


def garbage_self(model):
    """两个平台喂同一条垃圾：完全一致时合并是合理的，但要看清是什么在支撑。"""
    rows = []
    for name, title, desc, slug in garbage_cases():
        a, b = mk(name, title, desc, slug, keep_empty_slug=True)
        t0 = time.time()
        try:
            cands = match_pairs([a], [b], model=model, with_icon=False)
            c = cands[0] if cands else None
            rows.append({"case": name, "ok": True,
                         "score": round(c["score"], 4) if c else 0.0,
                         "kind": c["kind"] if c else None,
                         "auto": bool(c and c["score"] >= TH_AUTO),
                         "ms": round((time.time() - t0) * 1000, 1)})
        except Exception as e:  # noqa: BLE001
            rows.append({"case": name, "ok": False, "error": "%s: %s" % (type(e).__name__, e),
                         "ms": round((time.time() - t0) * 1000, 1)})
    return rows


def generic_words(model):
    """通用词互撞：API × API、Library × Library 这种不同项目的伪同物。"""
    rows = []
    for i, w in enumerate(GENERIC):
        for j, v in enumerate(GENERIC):
            if i >= j:
                continue
            a = mk("g%d" % i, w, "some library", w.lower().replace(" ", "-"))[0]
            b = mk("g%d" % j, v, "another library", v.lower().replace(" ", "-"))[1]
            try:
                c = match_pairs([a], [b], model=model, with_icon=False)
                c = c[0] if c else None
                rows.append({"pair": "%s|%s" % (w, v),
                             "score": round(c["score"], 3) if c else 0.0,
                             "kind": c["kind"] if c else None,
                             "auto": bool(c and c["score"] >= TH_AUTO),
                             "suspect": bool(c and c["score"] >= TH_SUSPECT)})
            except Exception as e:  # noqa: BLE001
                rows.append({"pair": "%s|%s" % (w, v), "error": str(e)})
    return rows


def random_popular_pairs(model, popular, n=20000):
    """热门池内随机取不同模组分对：看误报尾巴有多长。"""
    rows, worst = 0, []
    t0 = time.time()
    from modmatch import normalize as N
    for _ in range(n):
        a, b = random.sample(popular, 2)
        if N.canon_slug(a.title) == N.canon_slug(b.title):
            continue  # 同名本来就该合并，不算误报，跳过
        if N.identity_key(a.slug) and N.identity_key(a.slug) == N.identity_key(b.slug):
            continue  # 同一 slug 的兄弟条目（[Neo/Forge] 后缀），也是真阳性
        try:
            c = match_pairs([a], [b], model=model, with_icon=False)
        except Exception as e:  # noqa: BLE001
            return {"error": str(e)}
        if not c:
            continue
        rows += 1
        if c[0]["score"] >= TH_SUSPECT:
            worst.append((round(c[0]["score"], 4), a.title[:30], b.title[:30]))
    worst.sort(reverse=True)
    return {"pairs": n, "scored": rows, "over_suspect": len(worst),
            "over_auto": sum(1 for w in worst if w[0] >= TH_AUTO),
            "top": worst[:10], "sec": round(time.time() - t0, 2)}


def lev_stress():
    """病理输入：两条 5k 长、仅差一字符的标题，归一化编辑距离是 O(n·m)。"""
    a = "a" * 5000 + "b"
    b = "a" * 5000 + "c"
    t0 = time.time()
    from modmatch import normalize as N
    r = N.lev_ratio(a, b)
    return {"lev_ratio_5k_sec": round(time.time() - t0, 3), "value": round(r, 3)}


def load_corpus(path=None):
    """读一份真实语料（如 data/corpus/new_2026-12-05.json），转成 item 列表。
    语料结构：[{source,title,slug,authors,description,...}] 或 {src: [item...]}。"""
    if not path:
        return []
    if not os.path.isabs(path):
        path = os.path.join(ROOT, path)
    if not os.path.exists(path):
        print("⚠ 语料不存在：%s" % path)
        return []
    d = json.load(open(path, encoding="utf-8"))
    rows = d if isinstance(d, list) else [x for v in d.values()
                                          if isinstance(v, list) for x in v]
    return [item_of(x) for x in rows if isinstance(x, dict) and x.get("title")]


def main():
    model = load_model()
    data = json.load(open(os.path.join(ROOT, "data", "stress_100.json")))
    popular = [item_of(x) for x in data["modrinth"]] + \
              [item_of(x) for x in data["curseforge"]]
    corpus = []
    if "--corpus" in sys.argv:
        i = sys.argv.index("--corpus")
        corpus = load_corpus(sys.argv[i + 1] if i + 1 < len(sys.argv) else None)
    popular += corpus

    out = {"model": (model.get("meta") or {}).get("version"),
           "popular_items": len(popular), "corpus_items": len(corpus)}
    out["lev"] = lev_stress()
    out["garbage_vs_popular"] = garbage_vs_popular(model, popular)
    out["garbage_self"] = garbage_self(model)
    out["generic"] = generic_words(model)
    out["random_pairs"] = random_popular_pairs(model, popular)

    fails = [r for r in out["garbage_vs_popular"] + out["garbage_self"] if not r.get("ok")]
    auto = [r for r in out["garbage_vs_popular"] if r.get("auto")]
    auto_self = [r for r in out["garbage_self"] if r.get("auto")]
    gauto = [r for r in out["generic"] if r.get("auto")]

    print("== 模型 %s ｜ 池 %d 条（热门 %d + 语料 %d）"
          % (out["model"], out["popular_items"] + 0,
             out["popular_items"] - len(corpus), len(corpus)))
    print("1. 异常         : %d 条 %s" % (len(fails), [f["case"] for f in fails][:5]))
    print("2. 垃圾×热门被自动合并: %d 条 %s" % (len(auto), [(r["case"], r["max_score"], r["vs"]) for r in auto][:5]))
    print("3. 垃圾自撞自动合并  : %d 条 %s" % (len(auto_self), [(r["case"], r["score"], r["kind"]) for r in auto_self][:8]))
    print("4. 通用词互撞自动合并: %d/%d %s" % (len(gauto), len(out["generic"]), [(r["pair"], r["score"]) for r in gauto][:8]))
    print("5. 热门随机对  : %s" % json.dumps(out["random_pairs"], ensure_ascii=False)[:400])
    print("6. lev 病理    : %s" % out["lev"])
    slow = sorted(out["garbage_vs_popular"] + out["garbage_self"], key=lambda r: -r["ms"])[:5]
    print("7. 最慢 5 条   : %s" % [(r["case"], r["ms"]) for r in slow])

    if "--json" in sys.argv:
        print(json.dumps(out, ensure_ascii=False))
        with open(os.path.join(ROOT, "data", "fuzz_report.json"), "w") as f:
            json.dump(out, f, ensure_ascii=False, indent=1)
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
