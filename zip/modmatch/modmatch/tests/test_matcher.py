"""离线单测：不联网，全部用构造数据。"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import normalize as N
from modmatch import features as F
from modmatch.matcher import FALLBACK, score, aggregate
from modmatch.sources import ModItem


def mk(source, slug, title, author, desc, loaders, mcvers, cats, dl, icon=""):
    return ModItem(source=source, pid=source[:2] + ":" + slug, slug=slug, title=title, authors=[author],
                   description=desc, icon_url=icon, downloads=dl, loaders=loaders,
                   mc_versions=mcvers, categories=cats, url="https://x/%s" % slug)


class TestNormalize(unittest.TestCase):
    def test_canon_slug(self):
        self.assertEqual(N.canon_slug("Sodium Extra"), N.canon_slug("sodium-extra"))
        self.assertEqual(N.canon_slug("Xaero's Minimap"), "xaerosminimap")

    def test_lev(self):
        self.assertEqual(N.lev_ratio("sodium", "sodium"), 1.0)
        self.assertLess(N.lev_ratio("sodium", "create"), 0.2)
        self.assertGreater(N.lev_ratio("sodium", "soduim"), 0.6)   # 换位算两次编辑，0.667

    def test_mc_overlap_ignores_patch(self):
        a = ["1.20.1", "1.20.4"]
        b = ["1.20.2", "1.21"]
        self.assertAlmostEqual(N.mc_overlap(a, b), 0.5, places=6)  # 1.20.x 全归并到 (1,20)


class TestFeatures(unittest.TestCase):
    def test_same_mod_high(self):
        a = mk("modrinth", "sodium", "Sodium", "jellysquid3",
               "A high-performance rendering engine replacement for Minecraft",
               ["fabric", "neoforge"], ["1.20.1", "1.21"],
               ["optimization"], 259_000_000, "x")
        b = mk("curseforge", "sodium", "Sodium", "jellysquid3",
               "A modern rendering engine for Minecraft which greatly improves performance",
               ["fabric", "neoforge"], ["1.20.1", "1.21"],
               ["performance"], 168_000_000, "x")
        vec, d, block = F.extract(a, b, with_icon=False)
        self.assertGreater(d["slug_sim"], 0.99)
        self.assertGreater(d["title_sim"], 0.99)
        self.assertEqual(d["author_sim"], 1.0)
        self.assertGreater(d["desc_sim"], 0.35)
        self.assertGreater(block, 0.9)

    def test_different_mod_low(self):
        a = mk("modrinth", "sodium", "Sodium", "jellysquid3", "rendering engine",
               ["fabric"], ["1.20.1"], ["optimization"], 259_000_000)
        b = mk("curseforge", "jei", "Just Enough Items", "mezz", "item recipes viewer",
               ["forge"], ["1.19.2"], ["utility"], 654_000_000)
        vec, d, block = F.extract(a, b, with_icon=False)
        self.assertLess(block, 0.3)

    def test_unknown_icon_is_neutral(self):
        a = mk("modrinth", "s", "S", "a", "d", ["fabric"], ["1.20"], ["x"], 1, "")
        b = mk("curseforge", "s", "S", "a", "d", ["fabric"], ["1.20"], ["x"], 1, "")
        vec, d, _ = F.extract(a, b, with_icon=False)
        self.assertEqual(d["icon_sim"], 0.5)
        self.assertFalse(d["_icon_known"])


class TestMatcher(unittest.TestCase):
    def test_score_monotonic(self):
        a = mk("modrinth", "sodium", "Sodium", "jellysquid3", "rendering engine",
               ["fabric"], ["1.20.1"], ["optimization"], 100)
        b = mk("curseforge", "sodium", "Sodium", "jellysquid3", "rendering engine",
               ["fabric"], ["1.20.1"], ["performance"], 100)
        c = mk("curseforge", "jei", "Just Enough Items", "mezz", "recipes",
               ["forge"], ["1.19.2"], ["utility"], 9000)
        v1, _, _ = F.extract(a, b, with_icon=False)
        v2, _, _ = F.extract(a, c, with_icon=False)
        self.assertGreater(score(FALLBACK, v1), score(FALLBACK, v2))
        self.assertGreater(score(FALLBACK, v1), 0.8)

    def test_aggregate_one_to_one(self):
        mr = [mk("modrinth", "sodium", "Sodium", "jellysquid3", "rendering engine",
                 ["fabric"], ["1.20.1"], ["optimization"], 100)]
        cf = [mk("curseforge", "sodium", "Sodium", "jellysquid3", "rendering engine",
                 ["fabric"], ["1.20.1"], ["performance"], 90),
              mk("curseforge", "sodium", "Sodium", "jellysquid3", "rendering engine",
                 ["fabric"], ["1.20.1"], ["performance"], 90)]
        cf[1].pid = "cu:sodium-copy"     # 两条 CF 抢一条 MR，只能合并一个
        out = aggregate(mr, cf, model=FALLBACK, with_icon=False)
        merged = [e for e in out if e["method"] != "single"]
        self.assertEqual(len(merged), 1)
        pids = [s["id"] for e in out for s in e["sources"]]
        self.assertEqual(len(pids), len(set(pids)), "同一平台条目不能重复出现")


if __name__ == "__main__":
    unittest.main(verbosity=2)
