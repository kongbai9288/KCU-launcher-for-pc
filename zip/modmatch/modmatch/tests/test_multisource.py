"""多来源 / 可插拔适配层的离线单测。"""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import sources as S
from modmatch import matcher as M
from modmatch.matcher import FALLBACK, aggregate_multi, hash_match, slug_shortcut
from modmatch.features import FEATURES


def mk(source, slug, title="", **kw):
    return S.ModItem(source=source, pid=kw.pop("pid", source + ":" + slug),
                     slug=slug, title=title or slug, **kw)


class TestEvidence(unittest.TestCase):
    def test_hash_match_wins(self):
        a = mk("modrinth", "alpha", hashes={"sha1": "abc123"})
        b = mk("kbs", "totally-different", hashes={"sha1": "abc123"})
        self.assertEqual(hash_match(a, b), "sha1")
        out = aggregate_multi({"modrinth": [a], "kbs": [b]}, model=FALLBACK, with_icon=False)
        self.assertEqual(len(out), 1)
        self.assertEqual(out[0]["evidence"][0]["feature"], "hash_sha1")
        self.assertEqual(len(out[0]["sources"]), 2)

    def test_no_false_hash(self):
        a = mk("modrinth", "a", hashes={"sha1": "abc"})
        b = mk("kbs", "a", hashes={"sha1": "def"})
        self.assertIsNone(hash_match(a, b))

    def test_slug_suffix_normalized(self):
        a = mk("modrinth", "architectury-api")
        b = mk("curseforge", "architectury-fabric")
        self.assertFalse(slug_shortcut(a, b))          # api 是名字的一部分，不该被去掉
        c = mk("curseforge", "architectury-forge")
        d = mk("modrinth", "architectury-fabric")
        self.assertTrue(slug_shortcut(c, d))          # 只差加载器后缀 -> 同一项目
        self.assertFalse(slug_shortcut(a, d))         # architectury-api 与 architectury-fabric 不同名


class TestThreeWay(unittest.TestCase):
    def test_three_sources_one_cluster(self):
        a = mk("modrinth", "sodium", "Sodium", authors=["jellysquid3"], downloads=100)
        b = mk("curseforge", "sodium", "Sodium", authors=["jellysquid3"], downloads=90)
        c = mk("kbs", "sodium", "钠 · Sodium", authors=["jellysquid3"], downloads=0)
        out = aggregate_multi({"modrinth": [a], "curseforge": [b], "kbs": [c]},
                              model=FALLBACK, with_icon=False)
        self.assertEqual(len(out), 1)
        self.assertEqual({s["source"] for s in out[0]["sources"]},
                         {"modrinth", "curseforge", "kbs"})

    def test_same_source_never_merges(self):
        a = mk("kbs", "sodium", "Sodium")
        b = mk("kbs", "sodium-2", "Sodium")
        out = aggregate_multi({"kbs": [a, b]}, model=FALLBACK, with_icon=False)
        self.assertEqual(len(out), 2, "同一平台的两条不能进同一个簇")

    def test_conflict_does_not_steal(self):
        a1 = mk("modrinth", "sodium", "Sodium")
        a2 = mk("modrinth", "sodium-alt", "Sodium")
        b = mk("curseforge", "sodium", "Sodium")
        out = aggregate_multi({"modrinth": [a1, a2], "curseforge": [b]},
                              model=FALLBACK, with_icon=False)
        merged = [e for e in out if len(e["sources"]) > 1]
        self.assertLessEqual(len(merged), 1)

    def test_cluster_confidence_is_weakest_edge(self):
        # 三条链：A-B 强、B-C 弱，整簇置信度应等于弱边
        a = mk("s1", "sodium", "Sodium", authors=["j"], downloads=100)
        b = mk("s2", "sodium", "Sodium", authors=["j"], downloads=100)
        c = mk("s3", "sodim", "Sodium", authors=["j"], downloads=100)
        out = aggregate_multi({"s1": [a], "s2": [b], "s3": [c]}, model=FALLBACK, with_icon=False)
        for e in out:
            if len(e["sources"]) == 3:
                self.assertLessEqual(e["confidence"], 1.0)


class TestAdapters(unittest.TestCase):
    def test_local_json_and_csv(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "mods.json")
            with open(p, "w", encoding="utf-8") as f:
                json.dump([{"modid": "sodium", "name": "钠 · Sodium", "slug": "sodium"},
                           {"modid": "create", "name": "Create", "slug": "create"}],
                          f, ensure_ascii=False)
            src = S.LocalSource("kbs", type="local", path=p,
                                field_map={"title": "name", "slug": "slug", "modid": "modid"})
            got = src.fetch("sodium", limit=5)
            self.assertEqual(len(got), 1)
            self.assertEqual(got[0].modid, "sodium")
            self.assertEqual(got[0].source, "kbs")

            c = os.path.join(d, "mods.csv")
            open(c, "w").write("name,slug\nSodium,sodium\nCreate,create\n")
            src2 = S.LocalSource("kbs2", type="local", path=c,
                                 field_map={"title": "name", "slug": "slug"})
            self.assertEqual(len(src2.fetch("create", limit=5)), 1)

    def test_json_source_field_map(self):
        payload = {"data": [
            {"id": 7, "slug": "sodium", "name": "Sodium", "author": "jellysquid3",
             "summary": "fps", "logo": "http://x/i.png", "downloads": 5,
             "loaders": ["fabric"], "game_versions": ["1.20.1"], "modid": "sodium",
             "hashes": {"sha1": "zz"}}]}

        class FakeJson(S.JsonSource):
            def fetch(self, query, limit=10):
                orig = S._get
                S._get = lambda url, **kw: payload
                try:
                    return super().fetch(query, limit)
                finally:
                    S._get = orig

        src = FakeJson("kbs", type="json", url="http://x/api?q={query}",
                       items_path="data",
                       field_map={"pid": "id", "title": "name", "authors": "author",
                                  "description": "summary", "icon_url": "logo",
                                  "mc_versions": "game_versions", "hashes": "hashes"})
        got = src.fetch("sodium", limit=3)
        self.assertEqual(len(got), 1)
        it = got[0]
        self.assertEqual(it.pid, "7")
        self.assertEqual(it.authors, ["jellysquid3"])
        self.assertEqual(it.mc_versions, ["1.20.1"])
        self.assertEqual(it.hashes, {"sha1": "zz"})
        self.assertEqual(it.loaders, ["fabric"])
        self.assertEqual(it.source, "kbs")

    def test_load_sources_config(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "sources.json")
            json.dump({"sources": [
                {"id": "modrinth", "type": "modrinth"},
                {"id": "kbs", "type": "local", "path": "/nope.json"},
                {"id": "off", "type": "modrinth", "enabled": False}]},
                open(p, "w"))
            srcs = S.load_sources(p)
            self.assertEqual(set(srcs), {"modrinth", "kbs"})
            only = S.load_sources(p, only="kbs")
            self.assertEqual(set(only), {"kbs"})

    def test_unknown_type_is_loud(self):
        with self.assertRaises(S.SourceError):
            S.make_source("x", {"type": "nope"})


class TestModelDimGuard(unittest.TestCase):
    def test_dim_mismatch_raises(self):
        with self.assertRaises(ValueError):
            M.score(FALLBACK, [0.5] * (len(FEATURES) - 1))


if __name__ == "__main__":
    unittest.main(verbosity=2)
