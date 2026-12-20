"""暴力测试第 3 项：往真实模组名里灌 emoji / 颜文字 / 冷门字符。

关心的不是"能不能合并"，而是两件相反的事：
1. 装饰不该降低召回 —— 同一个模组，一边叫 "Sodium"，一边叫 "🚀 Sodium ✨"，必须还是一对。
2. 装饰不该制造假合并 —— 装饰词本身不能成为共同特征（"🔥" 出现在两个模组上不代表它们是同一个）。

基准用真实热门模组（data/stress_100.json），两边标题只差装饰，答案已知。
"""
import json
import os
import sys
import unicodedata

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import features as F
from modmatch.matcher import decide, load_model
from modmatch.sources import ModItem

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# ---------------------------------------------------------------- 装饰语料

EMOJI = ["🚀", "✨", "🔥", "💀", "⭐", "🧪", "🀄️", "🇨🇳", "👨‍👩‍👧‍👦", "🫠"]

KAOMOJI = ["(◕‿◕)", "(╯°□°）╯︵ ┻━┻", "٩(◕‿◕)۶", "(｡•̀ᴗ-)✧", "(=^･ω･^=)",
           "ʕ•ᴥ•ʔ", "(ノಠ益ಠ)ノ", "(*/ω＼*)", "orz", "_(:з」∠)_"]

# 冷门字符：必须能施加到任意真实模组名上，否则测的就不是"装饰"而是"改名"。
# 所以这里一律用"逐字符变换"，不用 "Sodium -> X" 这种模板替换。

FW = {chr(c): chr(c + 0xFEE0) for c in range(0x21, 0x7F)}
FW[" "] = "\u3000"

MATHB = {c: chr(0x1D41A + i) for i, c in enumerate("abcdefghijklmnopqrstuvwxyz")}
MATHB.update({c: chr(0x1D400 + i) for i, c in enumerate("ABCDEFGHIJKLMNOPQRSTUVWXYZ")})

SMALLCAPS = dict(zip("abcdefghijklmnopqrstuvwxyz",
                     "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘQʀꜱᴛᴜᴠᴡxʏᴢ"))

CYR = {"a": "а", "e": "е", "o": "о", "p": "р", "c": "с", "x": "х",
       "y": "у", "s": "ѕ", "i": "і", "j": "ј", "d": "ԁ", "h": "һ", "l": "ӏ"}

GRK = {"o": "ο", "a": "α", "p": "ρ", "v": "ν", "i": "ι", "k": "κ", "u": "υ"}


def tr(text, table):
    return "".join(table.get(c, c) for c in text)


def decorate(comb):
    return "".join(c + comb for c in text_of(comb, None)) if False else None


RARE = [
    ("全角", lambda t: tr(t, FW)),
    ("数学粗体", lambda t: tr(t, MATHB)),
    ("小型大写", lambda t: tr(t.lower(), SMALLCAPS)),
    ("西里尔同形", lambda t: tr(t, CYR)),
    ("希腊同形", lambda t: tr(t, GRK)),
    ("组合符叠加", lambda t: "".join(c + "\u0338" for c in t)),
    ("zalgo", lambda t: "".join(c + "\u0337\u0321" for c in t)),
    ("零宽插入", lambda t: "\u200b".join(t)),
    ("变体选择符", lambda t: t + "\ufe0f"),
    ("不换行空格", lambda t: t.replace(" ", "\u00a0")),
    ("窄空格", lambda t: t.replace(" ", "\u2009")),
    ("全角空格", lambda t: t.replace(" ", "\u3000")),
    ("装饰括号", lambda t: "【" + t + "】"),
    ("日式括号", lambda t: "「" + t + "」"),
    ("书名号", lambda t: "《" + t + "》"),
    ("装饰块", lambda t: "◤" + t + "◢"),
    ("符号词缀", lambda t: t + "™"),
    ("星号词缀", lambda t: "★ " + t + " ★"),
    ("闪电词缀", lambda t: t + " ⚡"),
    ("间隔号", lambda t: t.replace(" ", "·")),
    ("注音符号", lambda t: t + " ˙ㄒ"),
    ("半角片假名", lambda t: t + " ｿﾃﾞｨｳﾑ"),
    ("圈号", lambda t: "①" + t),
    # 这些是"整词替换"，只能拿固定词测，不能套到任意真名上
]

# 只能对固定基准成立的（整词抄袭类装饰），单独列出来
WORD_LEVEL = ["ᛋᛟᛞᛁᚢᛗ", "Sodium", "𝕾𝖔𝖉𝖎𝖚𝖒"]


def cases(base):
    """给一个真实模组名，生成所有能施加到它身上的装饰变体。"""
    out = [("裸名", base)]
    out += [("emoji 前缀 " + e, e + " " + base) for e in EMOJI[:4]]
    out += [("emoji 后缀 " + e, base + " " + e) for e in EMOJI[4:8]]
    out.append(("emoji 夹心", base[:3] + "💧" + base[3:]))
    out += [("颜文字 前缀 " + k, k + " " + base) for k in KAOMOJI[:4]]
    out += [("颜文字 后缀 " + k, base + " " + k) for k in KAOMOJI[4:8]]
    out.append(("颜文字 夹心", base[:2] + "(◕‿◕)" + base[2:]))
    for name, fn in RARE:
        try:
            out.append((name, fn(base)))
        except Exception:                      # noqa: BLE001
            pass
    return out


def item(title, src, pid):
    return ModItem(source=src, pid=pid, slug=title.lower().replace(" ", "-"),
                   title=title, authors=["tester"], description="a mod",
                   downloads=1000, loaders=["fabric"], mc_versions=["1.20.1"],
                   categories=["optimization"], url="https://x/" + pid)


def main():
    model = load_model()
    raw = json.load(open(os.path.join(ROOT, "data", "stress_100.json")))
    bases = [x["title"] for x in raw["modrinth"][:6]]   # 取几个真实热门模组名
    if "--corpus" in sys.argv:                          # 或改用真实新项目语料
        i = sys.argv.index("--corpus")
        p = sys.argv[i + 1] if i + 1 < len(sys.argv) else ""
        p = p if os.path.isabs(p) else os.path.join(ROOT, p)
        d = json.load(open(p, encoding="utf-8"))
        rows = d if isinstance(d, list) else [x for v in d.values()
                                             if isinstance(v, list) for x in v]
        bases = [x["title"] for x in rows if x.get("title")][:6]
    rows = []

    for base in bases:
        for name, decorated in cases(base):
            a = item(base, "modrinth", "m")
            b = item(decorated, "curseforge", "c")
            s, kind, detail = decide(a, b, model=model, with_icon=False)
            rows.append({"base": base, "case": name, "decorated": decorated[:40],
                         "score": round(s, 3), "kind": kind,
                         "tsim": round(detail.get("title_sim") or 0, 3),
                         "merged": bool(kind != "different" and s >= 0.55)})

    # 反向：两个不同模组都加同一个 emoji，不该因此更像
    cross = []
    for i in range(len(bases) - 1):
        x = item(bases[i] + " 🔥", "modrinth", "x%d" % i)
        y = item(bases[i + 1] + " 🔥", "curseforge", "y%d" % i)
        s, kind, detail = decide(x, y, model=model, with_icon=False)
        cross.append({"a": bases[i], "b": bases[i + 1], "score": round(s, 3),
                      "kind": kind, "merged": bool(kind != "different" and s >= 0.55)})

    fail = [r for r in rows if not r["merged"] and r["case"] != "裸名"]
    print("== 模型 %s ｜ 基准模组 %d 个 ｜ 变体 %d 个"
          % ((model.get("meta") or {}).get("version"), len(bases), len(rows)))
    print("1. 召回丢失（装饰后被判成不同模组）：%d / %d" % (len(fail), len(rows)))
    by_case = {}
    for r in fail:
        by_case.setdefault(r["case"].split(" ")[0], []).append(r)
    for k, v in sorted(by_case.items(), key=lambda kv: -len(kv[1])):
        print("   %-12s %d 个  最低分 %.2f  例：%r"
              % (k, len(v), min(x["score"] for x in v), v[0]["decorated"]))
    print("2. 交叉误并（两个不同模组都加 🔥）：%d / %d"
          % (sum(1 for c in cross if c["merged"]), len(cross)))
    for c in cross:
        if c["merged"]:
            print("   %.2f %s ✕ %s" % (c["score"], c["a"], c["b"]))
    worst = sorted(rows, key=lambda r: r["score"])[:5]
    print("3. 最低分 5 条：")
    for r in worst:
        print("   %.3f tsim=%.2f %-14s %r" % (r["score"], r["tsim"], r["case"], r["decorated"]))

    if "--json" in sys.argv:
        json.dump({"rows": rows, "cross": cross},
                  open(os.path.join(ROOT, "data", "special_report.json"), "w"),
                  ensure_ascii=False, indent=1)
    return 1 if fail else 0


if __name__ == "__main__":
    sys.exit(main())
