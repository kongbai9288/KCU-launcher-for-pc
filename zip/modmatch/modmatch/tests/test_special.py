"""特殊字符：emoji / 颜文字 / 冷门同形字符灌进真实模组名后，还能不能认出是同一个。

两条线：
- 召回：装饰不该让同一个模组分裂（🚀 Sodium ✨ 仍等于 Sodium）
- 精确：装饰不该成为共同特征（两个不同模组都加 🔥 不该因此合并）
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import normalize as N
from modmatch.matcher import decide, load_model, TH_SUSPECT
from modmatch.sources import ModItem

BASES = ["Sodium", "Fabric API", "Xaero's Minimap", "Create"]

DECORATED = [
    ("emoji 前缀", "🚀 {0}"),
    ("emoji 后缀", "{0} ✨"),
    ("emoji 夹心", None),
    ("国旗组合", "🇨🇳 {0}"),
    ("ZWJ 家庭", "👨‍👩‍👧‍👦 {0}"),
    ("颜文字 前缀", "(◕‿◕) {0}"),
    ("颜文字 后缀", "{0} (╯°□°）╯︵ ┻━┻"),
    ("颜文字 夹心", None),
    ("全角", None),
    ("数学粗体", None),
    ("小型大写", None),
    ("西里尔同形", None),
    ("希腊同形", None),
    ("组合符叠加", None),
    ("zalgo", None),
    ("零宽插入", None),
    ("变体选择符", "{0}\ufe0f"),
    ("装饰括号", "【{0}】"),
    ("书名号", "《{0}》"),
    ("符号词缀", "{0}™"),
    ("星号词缀", "★ {0} ★"),
    ("间隔号", None),
    ("圈号", "①{0}"),
]


def it(title, src, pid):
    return ModItem(source=src, pid=pid, slug=title.lower().replace(" ", "-"),
                   title=title, authors=["tester"], description="a mod",
                   downloads=1000, loaders=["fabric"], mc_versions=["1.20.1"],
                   url="https://x/" + pid)


class TestNormalize(unittest.TestCase):
    def test_confusables(self):
        cases = {
            "Ｓｏｄｉｕｍ": "sodium",             # 全角
            "𝐒𝐨𝐝𝐢𝐮𝐦": "sodium",                 # 数学粗体
            "ꜱᴏᴅɪᴜᴍ": "sodium",                 # 小型大写
            "Ѕоdium": "sodium",                 # 西里尔同形
            "Ѕodium": "sodium",                 # 希腊同形
            "S̸o̸d̸i̸u̸m̸": "sodium",                 # 组合符
            "S̷̢̛o̷̧͝d̵̨̛i̷̧̛ư̵̢m̷̧̛": "sodium",  # zalgo
            "🚀 Sodium ✨": "sodium",
            "(◕‿◕) Sodium": "sodium",
            "So\u200bdi\u200bum": "sodium",
        }
        for raw, want in cases.items():
            self.assertEqual(N.norm(raw), want, "norm(%r)" % raw)


class TestRecall(unittest.TestCase):
    """装饰后仍然是同一对。"""

    def test_decorations_do_not_split(self):
        model = load_model()
        bad = []
        for base in BASE:
            for name, tpl in DECORATED:
                if tpl is None:
                    continue
                dec = tpl.format(base)
                s, kind, _ = decide(it(base, "modrinth", "m"), it(dec, "curseforge", "c"),
                                    model=model, with_icon=False)
                if kind == "different" or s < TH_SUSPECT:
                    bad.append((base, name, round(s, 3), kind))
        self.assertEqual(bad, [], "装饰导致召回丢失：%r" % bad)

    def test_emoji_inside_word(self):
        model = load_model()
        s, kind, _ = decide(it("Sodium", "modrinth", "m"), it("Sod💧ium", "curseforge", "c"),
                            model=model, with_icon=False)
        self.assertNotEqual(kind, "different")
        self.assertGreaterEqual(s, TH_SUSPECT)


BASE = BASES


class TestPrecision(unittest.TestCase):
    """装饰不能变成共同特征。"""

    def test_same_emoji_two_mods(self):
        model = load_model()
        for a, b in [("Sodium", "Fabric API"), ("Create", "Xaero's Minimap")]:
            s, kind, _ = decide(it(a + " 🔥", "modrinth", "m"),
                                it(b + " 🔥", "curseforge", "c"),
                                model=model, with_icon=False)
            self.assertLess(s, TH_SUSPECT, "%s ✕ %s 都被 🔥 抬分了：%.3f" % (a, b, s))

    def test_same_kaomoji_two_mods(self):
        model = load_model()
        s, _, _ = decide(it("(◕‿◕) Sodium", "modrinth", "m"),
                         it("(◕‿◕) Create", "curseforge", "c"),
                         model=model, with_icon=False)
        self.assertLess(s, TH_SUSPECT)

    def test_generic_title_not_boosted(self):
        """通用名 + 装饰：同作者同名也不能抬到自动合并。"""
        model = load_model()
        # slug 不同（不是身份键相同），才轮得到模型；模型不能把通用名抬到能自动合并
        a = ModItem(source="modrinth", pid="m", slug="api", title="API", authors=["tester"],
                    description="a library", downloads=1000, loaders=["fabric"],
                    mc_versions=["1.20.1"], url="u1")
        b = ModItem(source="curseforge", pid="c", slug="api-mod", title="API 🔥",
                    authors=["tester"], description="a library", downloads=900,
                    loaders=["fabric"], mc_versions=["1.20.1"], url="u2")
        s, kind, _ = decide(a, b, model=model, with_icon=False)
        self.assertLess(s, 0.80)
        self.assertNotEqual(kind, "hash")


if __name__ == "__main__":
    unittest.main()
