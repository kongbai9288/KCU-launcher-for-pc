"""附加模组 / 同系列判定：这两个模组必须分开，而且不能只标"疑似"。

用户原话的意思：附加模组（Sodium Extra、Create: Copycats+ 这种）如果被标成"疑似同一模组"，
用户会被误导 —— 那不是"待确认的同一物"，那是"两个不同的模组"。
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import compat, features as F, output
from modmatch.matcher import aggregate_multi, load_model
from modmatch.sources import ModItem


def it(title, src="modrinth", pid="1", slug=None, dl=100, authors=("a",), desc="d"):
    return ModItem(source=src, pid=pid, slug=slug or title.lower().replace(" ", "-"),
                   title=title, authors=list(authors), description=desc, downloads=dl,
                   loaders=["fabric"], mc_versions=["1.20.1"], url="u")


def prof(title, **kw):
    return F.profile(it(title, **kw))


SAME = [("Sodium", "Sodium (Fabric)"), ("Sodium", "Sodium [Forge]"),
        ("Iceberg", "Iceberg [Neo/Forge]"), ("YUNG's API", "YUNG's API (Forge/NeoForge)"),
        ("Entity Culling", "Entity Culling Fabric/Forge"),
        ("Create: Copycats+", "Create: Copycats Plus"),
        ("Just Enough Items (JEI)", "Just Enough Items")]

ADDON = [("Sodium", "Sodium Extra"), ("Sodium", "Sodium Extras"),
         ("Create", "Create: Copycats+"), ("Create", "Create: Crafts & Additions"),
         ("Farmer's Delight", "Farmer's Delight Refabricated"),
         ("AE2", "AE2 Plus"), ("Jade", "Jade Additions"),
         ("Create", "Create: Steam 'n' Rails"),
         ("Refined Storage", "Refined Storage - JEI Integration")]

SIBLING = [("Xaero's Minimap", "Xaero's World Map"),
           ("Create: Copycats+", "Create: Connected"),
           ("Refined Storage - JEI Integration", "Refined Storage - Curios Integration")]

NEUTRAL = [("Cloth Config API", "Architectury API"),
           ("Particle Core", "Sodium Core Shader Support"),
           ("Dynamic Lights", "Sodium/Embeddium Dynamic Lights"),
           ("Sodium/Embeddium Extras", "Sodium Extras"),
           ("Moonlight", "Selene")]


class TestRelation(unittest.TestCase):
    def test_same(self):
        for a, b in SAME:
            r = F.relation(prof(a), prof(b))
            self.assertIsNotNone(r, "%s ✕ %s 应识别为同项目" % (a, b))
            self.assertEqual(r[0], "same", "%s ✕ %s -> %r" % (a, b, r))

    def test_addon(self):
        for a, b in ADDON:
            r = F.relation(prof(a), prof(b))
            self.assertIsNotNone(r, "%s ✕ %s 应识别为附加关系" % (a, b))
            self.assertEqual(r[0], "addon", "%s ✕ %s -> %r" % (a, b, r))
            self.assertTrue(r[1], "应给出证据词")

    def test_sibling(self):
        for a, b in SIBLING:
            r = F.relation(prof(a), prof(b))
            self.assertIsNotNone(r, "%s ✕ %s 应识别为同系列" % (a, b))
            self.assertEqual(r[0], "sibling", "%s ✕ %s -> %r" % (a, b, r))

    def test_neutral_not_judged(self):
        """普通差异交给模型，规则不要抢答（否则会误杀 Dynamic Lights 这类真合并）。"""
        for a, b in NEUTRAL:
            r = F.relation(prof(a), prof(b))
            self.assertIsNone(r, "%s ✕ %s 不该由规则裁决：%r" % (a, b, r))

    def test_plus_is_plus(self):
        """'+' 与 'Plus' 必须等价，否则同一个模组会被自己判成附加模组。"""
        self.assertEqual(F.relation(prof("Create: Copycats+"), prof("Create: Copycats Plus"))[0], "same")


class TestPipeline(unittest.TestCase):
    def setUp(self):
        self.model = load_model()

    def _run(self, pairs):
        mr = [it(t, "modrinth", "m%d" % i, dl=1000 - i) for i, (t, _) in enumerate(pairs)]
        cf = [it(u, "curseforge", "c%d" % i, dl=900 - i) for i, (_, u) in enumerate(pairs)]
        return aggregate_multi({"modrinth": mr, "curseforge": cf},
                               model=self.model, with_icon=False)

    def test_addon_not_merged_not_suspect(self):
        entries = self._run([("Sodium", "Sodium Extra")])
        self.assertEqual(len(entries), 2)
        for e in entries:
            self.assertEqual(e["method"], "single", "附加模组只能是单平台：%r" % e)
            self.assertEqual(len(e["sources"]), 1)

    def test_addon_is_linked(self):
        entries = self._run([("Sodium", "Sodium Extra")])
        rel = [r for e in entries for r in e["related"]]
        self.assertEqual(len(rel), 2, "两边都应指向对方")
        self.assertEqual(rel[0]["reason"], "附加模组")

    def test_sibling_not_merged(self):
        entries = self._run([("Xaero's Minimap", "Xaero's World Map")])
        self.assertEqual([e["method"] for e in entries], ["single", "single"])
        self.assertEqual(entries[0]["related"][0]["reason"], "同系列模组")

    def test_true_merge_still_merges(self):
        entries = self._run([("Sodium", "Sodium")])
        self.assertEqual(len(entries), 1)
        self.assertEqual(entries[0]["method"], "auto")

    def test_rename_still_merges(self):
        """改名不算兄弟：同作者 + 标题几乎相同 + 简介几乎相同 -> 仍交给模型判合并。"""
        a = it("Create Efficient Gauge", "modrinth", "m1", slug="createefficientgauge",
               authors=("user_x",), desc="A gauge for create machines")
        b = it("Create Efficient Visuals", "curseforge", "c1", slug="createefficientvisuals",
               authors=("user_x",), desc="A gauge for create machines")
        self.assertEqual(F.relation(F.profile(a), F.profile(b))[0], "sibling")
        entries = aggregate_multi({"modrinth": [a], "curseforge": [b]},
                                  model=self.model, with_icon=False)
        self.assertEqual(len(entries), 1, "改名对被关系闸门误杀了")


class TestOutput(unittest.TestCase):
    def test_related_in_result_and_check(self):
        model = load_model()
        mr = [it("Sodium", "modrinth", "m1", dl=1000)]
        cf = [it("Sodium Extra", "curseforge", "c1", dl=200)]
        entries = aggregate_multi({"modrinth": mr, "curseforge": cf},
                                  model=model, with_icon=False)
        res = output.build("sodium", entries, sources=[], model_meta=model.get("meta"))
        self.assertEqual(compat.check(res), [])
        ids = [e["id"] for e in res["entries"]]
        rel = res["entries"][0]["related"][0]
        self.assertIn(rel["id"], ids)
        self.assertEqual(rel["reason"], "附加模组")

    def test_text_shows_hint(self):
        model = load_model()
        entries = aggregate_multi({"modrinth": [it("Sodium", "modrinth", "m1", dl=1000)],
                                   "curseforge": [it("Sodium Extra", "curseforge", "c1", dl=200)]},
                                  model=model, with_icon=False)
        text = output.render_text(output.build("sodium", entries, model_meta=model.get("meta")))
        self.assertIn("附加模组 Sodium Extra", text)

    def test_v1_upgrade_has_empty_related(self):
        res, _ = compat.load({"items": [{"title": "X", "method": "single",
                                         "sources": [{"source": "modrinth", "slug": "x"}]}]})
        self.assertEqual(res["entries"][0]["related"], [])
        self.assertEqual(compat.check(res), [])


if __name__ == "__main__":
    unittest.main()
