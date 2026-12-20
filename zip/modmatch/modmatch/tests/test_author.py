"""同作者的两个方向：同名要更自信地合并，异名要单独出一份 JSON 而不是塞进主结果。"""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import cli, compat, output
from modmatch.matcher import aggregate_multi, load_model
from modmatch.sources import ModItem


def it(src, pid, title, slug, author, dl=1000, desc="d"):
    return ModItem(source=src, pid=pid, slug=slug, title=title, authors=[author],
                   description=desc, downloads=dl, loaders=["fabric"],
                   mc_versions=["1.20.1"], url="https://x/%s/%s" % (src, slug))


class TestSameAuthorSameTitle(unittest.TestCase):
    """同作者 + 同名：抬到 0.97，并且真的自动合并。"""

    def test_boost(self):
        model = load_model()
        mr = [it("modrinth", "m1", "Lithium", "lithium", "jellysquid3")]
        cf = [it("curseforge", "c1", "Lithium", "lithium-fabric", "jellysquid3")]
        entries = aggregate_multi({"modrinth": mr, "curseforge": cf},
                                  model=model, with_icon=False)
        self.assertEqual(len(entries), 1)
        self.assertEqual(entries[0]["method"], "auto")
        self.assertGreaterEqual(entries[0]["confidence"], 0.97)

    def test_evidence_names_it(self):
        """slug 不同（不是身份键相同）时才轮到"同作者同名"这条证据。"""
        model = load_model()
        entries = aggregate_multi(
            {"modrinth": [it("modrinth", "m1", "Lithium", "lithium", "jellysquid3")],
             "curseforge": [it("curseforge", "c1", "Lithium", "lithium-reforged", "jellysquid3")]},
            model=model, with_icon=False)
        self.assertEqual(len(entries), 1)
        self.assertEqual(entries[0]["evidence"][0]["feature"], "author_same_title")

    def test_different_author_not_boosted(self):
        model = load_model()
        entries = aggregate_multi(
            {"modrinth": [it("modrinth", "m1", "Lithium", "lithium", "someone")],
             "curseforge": [it("curseforge", "c1", "Lithium", "lithium-fabric", "other")]},
            model=model, with_icon=False)
        if len(entries) == 1:
            self.assertLess(entries[0]["evidence"][0]["feature"], "zzz")
            self.assertNotEqual(entries[0]["evidence"][0]["feature"], "author_same_title")


class TestCompanion(unittest.TestCase):
    def setUp(self):
        self.model = load_model()
        self.mr = [it("modrinth", "m1", "Sodium", "sodium", "jellysquid3", dl=9000),
                   it("modrinth", "m2", "Xaero's Minimap", "xaeros-minimap", "xaero96"),
                   it("modrinth", "m3", "Xaero's World Map", "xaeros-world-map", "xaero96")]
        self.cf = [it("curseforge", "c1", "Sodium", "sodium", "jellysquid3", dl=8000),
                   it("curseforge", "c2", "Sodium Extra", "sodium-extra", "FlashyReese", dl=3000)]
        self.entries = aggregate_multi({"modrinth": self.mr, "curseforge": self.cf},
                                       model=self.model, with_icon=False)
        self.main = output.build("sodium", self.entries, model_meta=self.model.get("meta"))
        self.comp = output.build_companion(self.main, self.entries)

    def test_schema(self):
        self.assertEqual(self.comp["schema"], "modmatch.companion/1")
        self.assertEqual(compat.check_companion(self.comp), [])

    def test_same_author_group(self):
        """Xaero 的两个模组：同作者、不同名 -> 进 same_author 分组。"""
        groups = {g["author_key"]: g for g in self.comp["same_author"]}
        self.assertIn("xaero96", groups)
        titles = [e["title"] for e in groups["xaero96"]["entries"]]
        self.assertEqual(sorted(titles), ["Xaero's Minimap", "Xaero's World Map"])

    def test_same_title_is_not_a_group(self):
        """Sodium 两边同名 -> 已经合并成一条，不该出现在"同作者异名"里。"""
        for g in self.comp["same_author"]:
            self.assertNotIn("jellysquid3", g["author_key"])

    def test_not_merged_pairs(self):
        pairs = {(p["left"]["title"], p["right"]["title"]): p for p in self.comp["not_merged"]}
        self.assertIn(("Sodium", "Sodium Extra"), pairs)
        self.assertTrue(pairs[("Sodium", "Sodium Extra")]["same_author"] is False)
        # 同作者的附加模组：既进 not_merged，也标 same_author
        # 同作者的附加模组，且必须跨平台才会被两两比较
        self.cf.append(it("curseforge", "c3", "Sodium Extra Plus", "sodium-extra-plus",
                          "FlashyReese", dl=200))
        self.mr.append(it("modrinth", "m9", "Sodium Extra", "sodium-extra",
                          "FlashyReese", dl=3000))
        entries = aggregate_multi({"modrinth": self.mr, "curseforge": self.cf},
                                  model=self.model, with_icon=False)
        main = output.build("sodium", entries, model_meta=self.model.get("meta"))
        comp = output.build_companion(main, entries)
        same = [p for p in comp["not_merged"] if p["same_author"]]
        self.assertTrue(same, "同作者的附加模组应标 same_author=True")

    def test_stats(self):
        self.assertEqual(self.comp["stats"]["same_author_groups"], len(self.comp["same_author"]))
        self.assertEqual(self.comp["stats"]["not_merged_pairs"], len(self.comp["not_merged"]))


class TestCliCompanion(unittest.TestCase):
    def test_offline_run_writes_two_files(self):
        cfg = {"sources": [
            {"id": "local", "type": "local",
             "path": os.path.join(os.path.dirname(__file__), "..", "data", "kbs_modlist.json")}]}
        with tempfile.TemporaryDirectory() as d:
            cpath = os.path.join(d, "sources.json")
            json.dump(cfg, open(cpath, "w"))
            out = os.path.join(d, "comp.json")
            res = cli.run("sodium", limit=5, with_icon=False, fmt="json",
                          config=cpath, companion=out)
            self.assertTrue(os.path.exists(out))
            comp = json.load(open(out))
            self.assertEqual(comp["schema"], "modmatch.companion/1")
            self.assertEqual(compat.check(comp), compat.check(comp))  # 不抛
            self.assertEqual(res["companion"]["schema"], "modmatch.companion/1")
            self.assertEqual(res["companion"]["not_merged_pairs"],
                             comp["stats"]["not_merged_pairs"])


if __name__ == "__main__":
    unittest.main()
