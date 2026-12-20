"""同 slug 但"跨加载器移植"：不能因为剥掉加载器词就直接 1.00。"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch.matcher import IDKEY_CONFLICT_CAP, _judge_pair, load_model
from modmatch.sources import ModItem

_DESC_A = ("Create is a technology mod that adds rotational force, contraptions, "
           "cogs, shafts, belts and automated machines to Minecraft.")
_DESC_PORT = ("This is the Fabric port of Create. It brings rotational force, contraptions, "
              "cogs, shafts, belts and automated machines to Fabric.")


def item(src, pid, slug, title, authors, desc, loaders):
    return ModItem(source=src, pid=pid, slug=slug, title=title, authors=list(authors),
                   description=desc, loaders=list(loaders), downloads=1000,
                   mc_versions=["1.21.1"], categories=[])


def judge(a, b):
    from modmatch.features import profile
    pa, pb = profile(a), profile(b)
    c = _judge_pair(a, pa, b, pb, load_model(), with_icon=False)
    return c


class IdkeyConflictTest(unittest.TestCase):
    def test_port_with_disjoint_loader_is_not_auto_merged(self):
        a = item("modrinth", "1", "create", "Create", ["simibubi"], _DESC_A, ["forge", "neoforge"])
        b = item("curseforge", "2", "create-fabric", "Create Fabric", ["tropheusj"],
                 _DESC_PORT, ["fabric"])
        c = judge(a, b)
        self.assertIsNotNone(c)
        self.assertEqual(c["score"], IDKEY_CONFLICT_CAP)
        self.assertTrue(c.get("idkey_conflict"))
        self.assertLess(c["score"], 0.80)

    def test_same_author_loader_split_still_merges(self):
        a = item("modrinth", "1", "createpowerloaderfabric", "Create: Power Loader (Fabric)",
                 ["lysine"], "Loads Create contraptions in chunks.", ["fabric"])
        b = item("curseforge", "2", "createpowerloader", "Create: Power Loader",
                 ["lysine"], "Loads Create contraptions in chunks.", ["forge"])
        c = judge(a, b)
        self.assertGreaterEqual(c["score"], 0.80)      # 同作者：照旧自动合并
        self.assertFalse(c.get("idkey_conflict"))

    def test_identical_slug_author_account_rename_keeps_merging(self):
        a = item("modrinth", "1", "carpet", "Carpet", ["altrisi"], "Carpet mod for 1.21.",
                 ["fabric"])
        b = item("curseforge", "2", "carpet", "Carpet", ["gnembon"], "Carpet mod for 1.21.",
                 ["fabric"])
        c = judge(a, b)
        self.assertEqual(c["score"], 1.0)
        self.assertTrue(c.get("same_name"))
        self.assertFalse(c.get("idkey_conflict"))

    def test_disjoint_loader_but_same_description_keeps_merging(self):
        a = item("modrinth", "1", "x-fabric", "X", ["a"], _DESC_A, ["fabric"])
        b = item("curseforge", "2", "x", "X", ["b"], _DESC_A, ["forge"])
        c = judge(a, b)
        self.assertEqual(c["score"], 1.0)


if __name__ == "__main__":
    unittest.main()
