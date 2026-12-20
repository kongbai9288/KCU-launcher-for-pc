"""同名闸门：同名不同作者不许自动合并；同作者改名要能合上。"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch.matcher import aggregate_multi, decide, load_model
from modmatch.sources import ModItem


def mk(source, slug, title, author, desc, dl=1000):
    return ModItem(source=source, pid=source[:2] + ":" + slug, slug=slug, title=title,
                   authors=[author], description=desc, icon_url="", downloads=dl,
                   loaders=["fabric"], mc_versions=["1.20.1"], categories=["utility"],
                   modid="", url="https://x/%s" % slug, hashes={})


class TestSameName(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.model = load_model()

    def test_same_slug_diff_author_diff_desc_not_merged(self):
        """CarpetGUI 实测：同名同 slug，却是两个人各自做的东西。"""
        a = mk("modrinth", "carpetgui", "CarpetGUI", "ryan100c", "An easy to use GUI for CarpetMod")
        b = mk("curseforge", "carpet-gui", "Carpet GUI", "Piscescup",
               "A graphical workspace for Carpet and supported Carpet addons.")
        s, kind, _ = decide(a, b, model=self.model)
        self.assertLess(s, 0.80, "同名不同作者、简介也不同，不能自动合并")
        entries = aggregate_multi({"modrinth": [a], "curseforge": [b]}, model=self.model,
                                  with_icon=False)
        self.assertEqual(len([e for e in entries if len(e["sources"]) > 1]), 0,
                         "必须各自成条")
        self.assertTrue(any(e["same_name"] for e in entries), "要互标'同名待确认'")

    def test_same_slug_same_desc_merged_and_flagged(self):
        """Ender Storage 那类：同名同 slug、作者不同但描述一致 —— 合并，并报备。"""
        a = mk("modrinth", "ender-storage", "Ender Storage", "covers1624",
               "linked color coded ender chests")
        b = mk("curseforge", "ender-storage", "Ender Storage", "Chicken_Bones",
               "linked color coded ender chests")
        entries = aggregate_multi({"modrinth": [a], "curseforge": [b]}, model=self.model,
                                  with_icon=False)
        self.assertEqual(len([e for e in entries if len(e["sources"]) > 1]), 1)
        self.assertTrue(entries[0]["same_name_conflict"], "作者对不上要进 companion 报备")

    def test_same_author_rename_is_merged(self):
        """Sodium Extras -> Sodium/Embeddium Extras：同作者、简介几乎一致，标题差一截也要合。"""
        a = mk("modrinth", "sodium-extras", "Sodium Extras", "Txni",
               "An add-on mod for Sodium that adds new features and customization.")
        b = mk("curseforge", "magnesium-extras", "Sodium/Embeddium Extras", "Txni",
               "An add-on mod for Sodium (and Embeddium) that adds new features and customization.")
        entries = aggregate_multi({"modrinth": [a], "curseforge": [b]}, model=self.model,
                                  with_icon=False)
        merged = [e for e in entries if len(e["sources"]) > 1]
        self.assertEqual(len(merged), 1, "同作者改名应该合上")
        self.assertEqual(merged[0]["method"], "auto")
        self.assertEqual(merged[0]["evidence"][0]["feature"], "author_same_desc")

    def test_author_suffix_digits(self):
        """frenk02 / frenk012 是同一个人的两个平台账号。"""
        from modmatch.features import _author_sim
        self.assertEqual(_author_sim({"frenk02"}, {"frenk012"}), 0.7)
        self.assertEqual(_author_sim({"ryan100c"}, {"piscescup"}), 0.0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
