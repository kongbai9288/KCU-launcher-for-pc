"""slug 分词（带杠的名字）与冒名识别。

两条边界必须同时成立：
  1. create-steam-n-rails / CreateSteamNRails / create_steam_n_rails 是同一个项目；
  2. sodium ✕ sodium-official（作者不同）绝不合并 —— 有人是恶意的。
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import normalize as N
from modmatch import matcher as M
from modmatch.matcher import decide
from modmatch.sources import ModItem


def mk(source, slug, title, author="someone", desc="x", dl=1000):
    return ModItem(source=source, pid=source + ":" + slug, slug=slug, title=title,
                   description=desc, authors=[author], downloads=dl, url="u",
                   icon_url="", loaders=["fabric"], mc_versions=["1.20.1"],
                   categories=[])


class TestSlugWords(unittest.TestCase):
    def test_separators(self):
        for s in ("create-steam-n-rails", "create_steam_n_rails",
                  "create.steam.n.rails", "Create: Steam 'n' Rails"):
            self.assertEqual(N.slug_core_words(s), ("create", "steam", "n", "rails"), s)

    def test_camel(self):
        self.assertEqual(N.slug_core_words("CreateSteamNRails"),
                         ("create", "steam", "nrails"))

    def test_loader_suffix_stripped(self):
        self.assertEqual(N.identity_key("architectury-fabric"),
                         N.identity_key("architectury-forge"))
        self.assertNotEqual(N.identity_key("architectury-api"), N.identity_key("architectury"))


class TestFormatVariants(unittest.TestCase):
    """同一个名字的不同写法，必须一律 1.00（确定性，不靠模型）。"""

    def check(self, slug_a, slug_b, title_a="", title_b=""):
        a = mk("modrinth", slug_a, title_a or slug_a)
        b = mk("curseforge", slug_b, title_b or slug_b)
        s, kind, _ = decide(a, b, with_icon=False)
        self.assertEqual(s, 1.0, "%s ✕ %s 得到 %.3f" % (slug_a, slug_b, s))
        self.assertIn(kind, ("slug", "hash"))

    def test_hyphen_underscore(self):
        self.check("create-steam-n-rails", "create_steam_n_rails")

    def test_slug_vs_spaced_title(self):
        self.check("create-steam-n-rails", "create-steam-n-rails",
                   "Create: Steam 'n' Rails", "Create Steam N Rails")

    def test_loader_suffix(self):
        self.check("sodium-fabric", "sodium-forge")

    def test_short_title_long_slug(self):
        """一侧标题只有副标题时，靠 slug 分词把分数救回来（不是 0）。"""
        a = mk("modrinth", "create-steam-n-rails", "Steam 'n' Rails")
        b = mk("curseforge", "create-steam-n-rails", "Create: Steam 'n' Rails")
        s, _, d = decide(a, b, with_icon=False)
        self.assertEqual(s, 1.0)
        self.assertGreaterEqual(d["title_sim"], 0.9)


class TestLookalike(unittest.TestCase):
    def assertNotMerged(self, slug_a, title_a, author_a, slug_b, title_b, author_b):
        a = mk("modrinth", slug_a, title_a, author_a)
        b = mk("curseforge", slug_b, title_b, author_b)
        s, kind, _ = decide(a, b, with_icon=False)
        self.assertLess(s, 0.55, "%s ✕ %s 被合并了 (%.3f)" % (slug_a, slug_b, s))

    def test_official(self):
        self.assertNotMerged("sodium", "Sodium", "jellysquid3",
                             "sodium-official", "Sodium Official", "someguy")

    def test_port(self):
        self.assertNotMerged("create", "Create", "simibubi",
                             "create-fabric-port", "Create Fabric Port", "randomdev")

    def test_platform_prefix(self):
        self.assertNotMerged("jei", "Just Enough Items", "mezz",
                             "mc-jei", "MC JEI", "stealer")

    def test_same_author_not_flagged(self):
        """同作者加 official 不算冒名（作者自己开的官方分装）。"""
        a = mk("modrinth", "sodium", "Sodium", "jellysquid3")
        b = mk("curseforge", "sodium-official", "Sodium Official", "jellysquid3")
        _, _, d = decide(a, b, with_icon=False)
        self.assertNotIn("lookalike", d)

    def test_plain_different_names_not_flagged(self):
        """名字不相像就不该被打成冒名（避免误报把正常条目挂上红标）。"""
        a = mk("modrinth", "jei", "Just Enough Items", "mezz")
        b = mk("curseforge", "roughly-enough-items", "Roughly Enough Items", "shedaniel")
        s, _, d = decide(a, b, with_icon=False)
        self.assertNotIn("lookalike", d)


class TestPidCollapse(unittest.TestCase):
    """pid 缺失/重复会把两个不相干的模组并成一条 —— 这是最难看的一种错。"""

    def test_missing_pid_not_merged(self):
        a = mk("modrinth", "sodium", "Sodium")
        b = mk("modrinth", "jei", "Just Enough Items")
        a.pid = b.pid = ""                      # 平台没给 id
        groups = {"modrinth": [a], "curseforge": [b]}
        entries = M.aggregate_multi(groups, with_icon=False)
        self.assertEqual(len(entries), 2)

    def test_duplicate_pid_not_merged(self):
        a = mk("curseforge", "sodium", "Sodium")
        b = mk("curseforge", "jei", "Just Enough Items")
        b.pid = a.pid                            # 同一来源内 id 撞了
        entries = M.aggregate_multi({"curseforge": [a, b]}, with_icon=False)
        self.assertEqual(len(entries), 2)


if __name__ == "__main__":
    unittest.main()
