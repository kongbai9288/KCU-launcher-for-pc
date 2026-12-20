"""下载页模式：请求预算、命中即停、强制不开 deep，以及请求计数。"""
import io
import json
import unittest

from modmatch import files as F
from modmatch import matcher, sources
from modmatch.sources import ModItem


def mk(source, pid, title="Iris Shaders", score=None, kind="model", tsim=0.8):
    a = ModItem(source=source, pid=pid, slug=pid, title=title, description="d",
                downloads=1, loaders=[], mc_versions=[], categories=[])
    b = ModItem(source="curseforge" if source != "curseforge" else "modrinth",
                pid=pid + "c", slug=pid, title=title, description="d",
                downloads=1, loaders=[], mc_versions=[], categories=[])
    return {"a": a, "b": b, "score": 0.62 if score is None else score, "kind": kind,
            "detail": {"title_sim": tsim, "author_sim": 0.0, "desc_sim": 0.6}}


class BudgetTest(unittest.TestCase):
    def setUp(self):
        F.clear_mem()
        self._orig_fp = F.fingerprints
        self._orig_get, self._orig_put, self._orig_cget = (sources._get, F._cache_put, F._cache_get)

    def tearDown(self):
        F.fingerprints = self._orig_fp            # 别把假指纹漏给后面的用例
        sources._get, F._cache_put, F._cache_get = (self._orig_get, self._orig_put, self._orig_cget)
        F.clear_mem()

    def test_budget_limits_pairs(self):
        calls = []
        F.fingerprints = lambda s, p: calls.append((s, p)) or {"sha1": [], "kn": []}
        pairs = [mk("modrinth", str(i), score=0.9 - i * 0.01) for i in range(5)]
        matcher._file_evidence(pairs, budget=2)
        self.assertEqual(len(set(calls)), 4)      # 2 对 × 两侧

    def test_stop_on_hit_marks_rest_unchecked(self):
        F.fingerprints = lambda s, p: {"sha1": ["same"], "kn": []}
        pairs = [mk("modrinth", str(i), score=0.9 - i * 0.01) for i in range(3)]
        matcher._file_evidence(pairs, budget=3, stop_on_hit=True)
        self.assertEqual([bool(p.get("file_unchecked")) for p in pairs],
                         [False, True, True])

    def test_stop_on_hit_stops_early(self):
        calls = []

        def fake(s, p):
            calls.append((s, p))
            return {"sha1": ["same"], "kn": []}   # 第一对就同文件
        F.fingerprints = fake
        pairs = [mk("modrinth", str(i), score=0.9 - i * 0.01) for i in range(5)]
        matcher._file_evidence(pairs, budget=5, stop_on_hit=True)
        self.assertEqual(len(calls), 2)           # 只打了一对的两次
        self.assertEqual(pairs[0]["score"], 1.0)

    def test_stop_on_hit_keeps_going_when_no_hit(self):
        calls = []
        F.fingerprints = lambda s, p: calls.append((s, p)) or {
            "sha1": [s + p], "kn": [[s, 1]]}
        pairs = [mk("modrinth", str(i), score=0.9 - i * 0.01) for i in range(3)]
        matcher._file_evidence(pairs, budget=3, stop_on_hit=True)
        self.assertEqual(len(calls), 6)

    def test_mem_cache_avoids_second_request(self):
        calls = []
        sources._get = lambda *a, **k: calls.append(a) or {"data": []}
        F._cache_put = lambda *a, **k: None
        F._cache_get = lambda *a, **k: None
        F.fingerprints("curseforge", "238222")
        F.fingerprints("curseforge", "238222")
        self.assertEqual(len(calls), 1)

    def test_error_is_cached_in_mem(self):
        calls = []
        def boom(*a, **k):
            calls.append(a)
            raise RuntimeError("network down")
        sources._get = boom
        F._cache_get = lambda *a, **k: None
        a = F.fingerprints("curseforge", "999991")
        b = F.fingerprints("curseforge", "999991")
        self.assertEqual(len(calls), 1)
        self.assertIn("error", a)
        self.assertIn("error", b)


class PageModeTest(unittest.TestCase):
    def test_download_page_forces_budget_and_no_deep(self):
        seen = {}
        orig = matcher.match_pairs

        def spy(*a, **k):
            seen.update(k)
            return []
        matcher.match_pairs = spy
        try:
            it = ModItem(source="modrinth", pid="1", slug="a", title="A", description="d",
                         downloads=1, loaders=[], mc_versions=[], categories=[])
            matcher.aggregate_multi({"modrinth": [it]}, page="download", deep=True,
                                    file_check=True)
        finally:
            matcher.match_pairs = orig
        self.assertEqual(seen["file_budget"], 2)
        self.assertTrue(seen["file_stop_on_hit"])
        self.assertFalse(seen["deep"])

    def test_search_page_keeps_wide_budget(self):
        seen = {}
        orig = matcher.match_pairs

        def spy(*a, **k):
            seen.update(k)
            return []
        matcher.match_pairs = spy
        try:
            it = ModItem(source="modrinth", pid="1", slug="a", title="A", description="d",
                         downloads=1, loaders=[], mc_versions=[], categories=[])
            matcher.aggregate_multi({"modrinth": [it]}, page="search", file_check=True)
        finally:
            matcher.match_pairs = orig
        self.assertEqual(seen["file_budget"], matcher.MAX_FILE_CHECKS)
        self.assertFalse(seen["file_stop_on_hit"])


class _Resp(io.BytesIO):
    headers = {}

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


class StatsTest(unittest.TestCase):
    def test_get_counts_requests_and_bytes(self):
        class Op:
            def open(self, req, timeout=None):
                return _Resp(json.dumps({"ok": 1}).encode())
        orig = sources._OPENER
        sources._OPENER = Op()
        sources.reset_stats()
        try:
            self.assertEqual(sources._get("https://api.modrinth.com/v2/tag/game_version"),
                             {"ok": 1})
        finally:
            sources._OPENER = orig
        st = sources.get_stats()
        self.assertEqual(st["requests"], 1)
        self.assertGreater(st["bytes"], 0)


class GzipTest(unittest.TestCase):
    def test_gzip_response_is_decoded(self):
        import gzip as _gz
        payload = {"ok": 1, "rows": [{"id": i, "name": "sodium %d" % i} for i in range(400)]}
        body = _gz.compress(json.dumps(payload).encode())

        class R(_Resp):
            headers = {"Content-Encoding": "gzip", "Content-Length": str(len(body))}

        class Op:
            def open(self, req, timeout=None):
                return R(body)
        orig = sources._OPENER
        sources._OPENER = Op()
        sources.reset_stats()
        try:
            self.assertEqual(sources._get("https://api.modrinth.com/v2/tag/game_version"),
                             payload)
        finally:
            sources._OPENER = orig
        st = sources.get_stats()
        self.assertLess(st["wire"], st["bytes"])       # 确实省了下行字节

    def test_gzip_bomb_is_capped(self):
        import gzip as _gz
        from modmatch import guard
        bomb = _gz.compress(b"a" * (guard.MAX_JSON_BYTES + 10))
        with self.assertRaises(guard.BudgetExceeded):
            guard.gunzip_capped(bomb, 1024)


if __name__ == "__main__":
    unittest.main()
