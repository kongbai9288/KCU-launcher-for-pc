"""污染检查：我们的结论会不会被"别人塞进来的东西"改写。

和第九轮的敌意输入不同：那一轮问"会不会崩/会不会被骗着执行"，
这一轮问**"判据本身会不会被污染"** —— 缓存、别名表、平台数据里的冗余副本、
伪造的同名条目，能不能把一条错结论灌进结果里。
"""
import json
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import icons, output, sanitize as S
from modmatch import matcher as M
from modmatch.sources import ModItem


def mk(source, slug, title, authors=("a",), downloads=1000, pid=None, raw=None):
    return ModItem(source=source, pid=pid or source + ":" + slug, slug=slug,
                   title=title, description="d", authors=list(authors),
                   downloads=downloads, url="https://modrinth.com/mod/x",
                   icon_url="", loaders=["fabric"], mc_versions=["1.20"],
                   categories=[], raw=raw or {})


class TestRawDoesNotAffectJudgement(unittest.TestCase):
    """原文只是搭车输出，绝不能改变任何分数。"""

    def test_same_score_with_and_without_raw(self):
        a = mk("modrinth", "sodium", "Sodium")
        b = mk("curseforge", "sodium", "Sodium")
        a2 = mk("modrinth", "sodium", "Sodium",
                raw={"name": "Sodium", "downloads": 999999999, "slug": "sodium"})
        b2 = mk("curseforge", "sodium", "Sodium", raw={"name": "Sodium"})
        s1, k1, _ = M.decide(a, b, with_icon=False)
        s2, k2, _ = M.decide(a2, b2, with_icon=False)
        self.assertEqual((s1, k1), (s2, k2))

    def test_raw_cannot_inject_fields(self):
        """原文里塞 hashes / icon_url 之类的键，不能反过来影响判定。"""
        a = mk("modrinth", "totally-a", "Totally A", authors=("aa",),
               raw={"hashes": {"sha1": "deadbeef"}, "icon_url": "https://modrinth.com/x.png"})
        b = mk("curseforge", "totally-b", "Something Else", authors=("bb",),
               raw={"hashes": {"sha1": "deadbeef"}, "icon_url": "https://modrinth.com/x.png"})
        a.description, b.description = "completely unrelated thing one", "another text here"
        a.loaders, b.loaders = ["fabric"], ["forge"]
        s, kind, _ = M.decide(a, b, with_icon=True)
        self.assertNotEqual(kind, "hash")
        self.assertLess(s, M.TH_AUTO, "原文里的哈希不能当证据抬分")


class TestRawHygiene(unittest.TestCase):
    def test_raw_is_cleaned(self):
        raw, meta = S.clean_payload({"name": "So\u202edium<img src=x>", "n": 1})
        self.assertNotIn("\u202e", raw["name"])
        self.assertNotIn("<", raw["name"])
        self.assertFalse(meta["truncated"])

    def test_raw_is_capped(self):
        raw, meta = S.clean_payload({"desc": "x" * 100000, "a": 1, "b": 2, "c": 3,
                                     "d": 4, "e": 5})
        self.assertLessEqual(meta["bytes"], S.MAX_RAW_BYTES)
        self.assertTrue(meta["truncated"])

    def test_raw_depth_limited(self):
        deep = {"a": {"b": {"c": {"d": {"e": {"f": 1}}}}}}
        raw, meta = S.clean_payload(deep)
        self.assertTrue(meta["truncated"])

    def test_raw_survives_roundtrip_in_result(self):
        entries = M.aggregate_multi({
            "modrinth": [mk("modrinth", "sodium", "Sodium", raw={"name": "Sodium"})],
            "curseforge": [mk("curseforge", "sodium", "Sodium", raw={"name": "Sodium"})],
        }, with_icon=False)
        res = output.build("sodium", entries, sources=["modrinth", "curseforge"])
        off = res["entries"][0]["offers"][0]
        self.assertIsInstance(off["raw"], dict)
        self.assertEqual(res["entries"][0]["decided_by"], "slug")
        # 能被 JSON 序列化（结果文件要落盘）
        json.dumps(res, ensure_ascii=False)


class TestHijack(unittest.TestCase):
    """伪造条目能不能劫持展示与合并。"""

    def test_long_title_cannot_hijack_display(self):
        real = mk("modrinth", "sodium", "Sodium", authors=("jellysquid3",), downloads=10_000_000)
        fake = mk("curseforge", "sodium", "S" + "o" * 300 + "dium (OFFICIAL) [100% SAFE]",
                  authors=("someone",), downloads=50)
        entries = M.aggregate_multi({"modrinth": [real], "curseforge": [fake]},
                                    with_icon=False)
        self.assertEqual(entries[0]["title"], "Sodium")

    def test_same_slug_different_author_flagged(self):
        real = mk("modrinth", "sodium", "Sodium", authors=("jellysquid3",))
        fake = mk("curseforge", "sodium", "Sodium", authors=("someoneelse",))
        entries = M.aggregate_multi({"modrinth": [real], "curseforge": [fake]},
                                    with_icon=False)
        self.assertTrue(entries[0].get("same_name_conflict"), "同 slug 异作者必须被报备")
        res = output.build("sodium", entries, sources=["modrinth", "curseforge"])
        self.assertTrue(res["entries"][0]["needs_review"])

    def test_duplicate_copy_cannot_inflate_cluster(self):
        """同一来源塞 20 条一样的记录，不该产生 20 个来源。"""
        items = [mk("curseforge", "sodium", "Sodium", pid="cf-%d" % i) for i in range(20)]
        entries = M.aggregate_multi({
            "modrinth": [mk("modrinth", "sodium", "Sodium")],
            "curseforge": items}, with_icon=False)
        self.assertEqual(len(entries), 1)
        srcs = [s["source"] for s in entries[0]["sources"]]
        self.assertEqual(sorted(srcs), ["curseforge", "modrinth"], "每来源只留一条")

    def test_high_download_fake_only_promotes_itself(self):
        """假包下载量刷得很高，也只能当它自己的 primary，不能连正版一起改写。"""
        real = mk("modrinth", "sodium", "Sodium", downloads=100)
        fake = mk("curseforge", "sodium-official", "Sodium Official",
                  authors=("attacker",), downloads=9_000_000)
        entries = M.aggregate_multi({"modrinth": [real], "curseforge": [fake]},
                                    with_icon=False)
        titles = [e["title"] for e in entries]
        self.assertIn("Sodium", titles)
        self.assertIn("Sodium Official", titles)


class TestCachePoisoning(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.join(os.path.dirname(__file__), "..", "data", "_cachetest")
        os.makedirs(self.tmp, exist_ok=True)
        self._old = icons.ICON_DIR
        icons.ICON_DIR = self.tmp
        self._fetch = icons.fetch_bytes

    def tearDown(self):
        icons.ICON_DIR = self._old
        icons.fetch_bytes = self._fetch
        for f in os.listdir(self.tmp):
            os.remove(os.path.join(self.tmp, f))
        os.rmdir(self.tmp)

    def test_copied_cache_entry_is_rejected(self):
        """把 A 的缓存文件复制成 B 的，B 必须不认（否则图标证据张冠李戴）。"""
        icons.fetch_bytes = lambda url: b""
        p = icons._path("https://cdn.modrinth.com/data/A/icon.webp")
        with open(p, "w") as f:
            json.dump({"v": icons.CACHE_VER, "h": 12345, "why": "static",
                       "u": "https://cdn.modrinth.com/data/A/icon.webp"}, f)
        same, _ = icons._read_cache(p, "https://cdn.modrinth.com/data/A/icon.webp")
        other, _ = icons._read_cache(p, "https://cdn.modrinth.com/data/B/icon.webp")
        self.assertTrue(same)
        self.assertFalse(other)

    def test_structured_garbage_rejected(self):
        p = icons._path("https://cdn.modrinth.com/data/C/icon.webp")
        for bad in ({"v": 99}, {"v": icons.CACHE_VER, "h": "x"},
                    {"v": icons.CACHE_VER, "h": 2 ** 70}, {"v": icons.CACHE_VER, "why": "??"}):
            with open(p, "w") as f:
                json.dump(bad, f)
            ok, _ = icons._read_cache(p, "https://cdn.modrinth.com/data/C/icon.webp")
            self.assertFalse(ok, bad)


class TestAliasAbuse(unittest.TestCase):
    def test_alias_cannot_merge_unrelated(self):
        """别名表被塞进一组"毫无关系"的条目时，至少在结构上要求成组、不重复。"""
        from modmatch import integrity as I
        I.check_alias({"groups": [["modrinth:sodium", "curseforge:jei"]]})  # 结构合法
        with self.assertRaises(I.IntegrityError):
            I.check_alias({"groups": [["modrinth:sodium", "curseforge:jei"],
                                     ["modrinth:sodium", "curseforge:x"]]})


if __name__ == "__main__":
    unittest.main()
