"""配对缓存：内容没变就复用，变一个字段就重算，换权重就整批失效。"""
import os
import tempfile
import unittest

from modmatch import matcher, pcache
from modmatch.sources import ModItem


def mk(source="modrinth", pid="1", title="Sodium", **kw):
    d = dict(source=source, pid=pid, slug=pid, title=title, description="fast renderer",
             authors=["jellysquid3"], downloads=100, loaders=["fabric"],
             mc_versions=["1.20.1"], categories=["optimization"], icon_url="http://x/i.png")
    d.update(kw)
    return ModItem(**d)


class SigTest(unittest.TestCase):
    def test_stable_across_unrelated_fields(self):
        a = mk()
        b = mk(raw={"whatever": 1}, url="http://other")
        self.assertEqual(pcache.item_sig(a), pcache.item_sig(b))

    def test_changes_when_title_changes(self):
        self.assertNotEqual(pcache.item_sig(mk()), pcache.item_sig(mk(title="Sodium Plus")))

    def test_downloads_alone_do_not_invalidate(self):
        # 下载量每天都在涨，不能因此把整库缓存作废
        self.assertEqual(pcache.item_sig(mk()), pcache.item_sig(mk(downloads=999999)))

    def test_changes_when_icon_or_author_changes(self):
        self.assertNotEqual(pcache.item_sig(mk()), pcache.item_sig(mk(icon_url="http://y/i.png")))
        self.assertNotEqual(pcache.item_sig(mk()), pcache.item_sig(mk(authors=["other"])))

    def test_pair_key_symmetric(self):
        a, b = pcache.item_sig(mk()), pcache.item_sig(mk("curseforge", "2"))
        self.assertEqual(pcache.pair_key(a, b), pcache.pair_key(b, a))

    def test_key_depends_on_model_and_icon_flag(self):
        a, b = pcache.item_sig(mk()), pcache.item_sig(mk("curseforge", "2"))
        self.assertNotEqual(pcache.pair_key(a, b, "m1"), pcache.pair_key(a, b, "m2"))
        self.assertNotEqual(pcache.pair_key(a, b, "m1", True),
                            pcache.pair_key(a, b, "m1", False))


class StoreTest(unittest.TestCase):
    def test_download_ratio_drift_invalidates(self):
        c = pcache.PairCache(path=os.path.join(self.dir, "d.json"), model_fp="fp")
        a, b = pcache.item_sig(mk()), pcache.item_sig(mk("curseforge", "2"))
        c.put(a, b, {"score": 0.8, "kind": "model"}, (100, 100))
        self.assertIsNotNone(c.get(a, b, (110, 100)))     # 同步上涨：仍命中
        self.assertIsNone(c.get(a, b, (5000, 100)))       # 比值变了：重算

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.path = os.path.join(self.dir, "pairs.json")

    def test_roundtrip_and_reuse(self):
        c1 = pcache.PairCache(path=self.path, model_fp="fp1")
        a, b = pcache.item_sig(mk()), pcache.item_sig(mk("curseforge", "2"))
        self.assertIsNone(c1.get(a, b))
        c1.put(a, b, {"score": 0.9, "kind": "model"})
        self.assertEqual(c1.flush(), 1)
        c2 = pcache.PairCache(path=self.path, model_fp="fp1")
        self.assertEqual(c2.get(a, b)["score"], 0.9)

    def test_model_change_invalidates(self):
        c1 = pcache.PairCache(path=self.path, model_fp="fp1")
        a, b = pcache.item_sig(mk()), pcache.item_sig(mk("curseforge", "2"))
        c1.put(a, b, {"score": 0.9, "kind": "model"})
        c1.flush()
        c2 = pcache.PairCache(path=self.path, model_fp="fp2")
        self.assertIsNone(c2.get(a, b))

    def test_disabled_writes_nothing(self):
        c = pcache.PairCache(path=self.path, enabled=False)
        a, b = pcache.item_sig(mk()), pcache.item_sig(mk("curseforge", "2"))
        c.put(a, b, {"score": 1})
        self.assertEqual(c.flush(), 0)
        self.assertFalse(os.path.exists(self.path))


class WiringTest(unittest.TestCase):
    def test_cached_pair_skips_judgement(self):
        self.dir = tempfile.mkdtemp()
        cache = pcache.PairCache(path=os.path.join(self.dir, "p.json"), model_fp="fp")
        calls = []
        orig = matcher._judge_pair

        def counting(*a, **k):
            calls.append(1)
            return orig(*a, **k)
        matcher._judge_pair = counting
        try:
            a, b = mk(), mk("curseforge", "2")
            matcher.match_pairs([a], [b], pair_cache=cache)       # 冷：算
            cold = len(calls)
            cache.flush()
            cache2 = pcache.PairCache(path=cache.path, model_fp="fp")
            matcher.match_pairs([a], [b], pair_cache=cache2)      # 热：不算
        finally:
            matcher._judge_pair = orig
        self.assertGreater(cold, 0)
        self.assertEqual(len(calls), cold)

    def test_changed_title_recomputes_only_that_pair(self):
        self.dir = tempfile.mkdtemp()
        path = os.path.join(self.dir, "p.json")
        a, b = mk(), mk("curseforge", "2")
        c = mk("curseforge", "3", title="Lithium")
        cache = pcache.PairCache(path=path, model_fp="fp")
        matcher.match_pairs([a], [b, c], pair_cache=cache)
        cache.flush()
        cache2 = pcache.PairCache(path=path, model_fp="fp")
        calls = []
        orig = matcher._judge_pair

        def counting(*args, **k):
            calls.append((args[0].title, args[2].title))
            return orig(*args, **k)
        matcher._judge_pair = counting
        try:
            b2 = mk("curseforge", "2", title="Sodium (renamed)")   # 只有它变了
            matcher.match_pairs([a], [b2, c], pair_cache=cache2)
        finally:
            matcher._judge_pair = orig
        # 只算了与改过名那条相关的一对；(a, Lithium) 那对直接复用
        self.assertEqual(len(calls), 1)
        self.assertIn("Sodium (renamed)", set(sum((list(c) for c in calls), [])))


if __name__ == "__main__":
    unittest.main()
