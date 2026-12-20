"""零下载的文件指纹：下载页要的就是这个。"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import files as F
from modmatch import matcher


class NormNameTest(unittest.TestCase):
    def test_strips_ext_and_version(self):
        self.assertEqual(F._norm_name("sodium-fabric-0.5.8+mc1.20.1.jar"), "sodiumfabric")
        self.assertEqual(F._norm_name("mods/Create-6.0.10.jar"), "create")

    def test_keeps_meaningful_words(self):
        self.assertIn("extra", F._norm_name("SodiumExtra-1.2.3.jar"))


class CompareTest(unittest.TestCase):
    def test_same_sha1_wins(self):
        a = {"sha1": ["aa" * 20], "kn": []}
        b = {"sha1": ["aa" * 20], "kn": []}
        self.assertEqual(F.compare(a, b)[0], "same_file")

    def test_same_name_and_size(self):
        a = {"sha1": ["aa"], "kn": [["sodium", 1000]]}
        b = {"sha1": ["bb"], "kn": [["sodium", 1000]]}
        self.assertEqual(F.compare(a, b)[0], "same_build")

    def test_same_name_diff_size_is_another_build(self):
        a = {"sha1": ["aa"], "kn": [["sodium", 1000]]}
        b = {"sha1": ["bb"], "kn": [["sodium", 2200]]}
        self.assertEqual(F.compare(a, b)[0], "different_build")

    def test_disjoint_hashes_are_not_evidence(self):
        # 两侧各只有一个 sha1 且互不相交、连文件名都没有 —— 这能说明什么？
        # 说明我们各自只看到了窗口里的一小截，不能断言"不是同一个文件"。
        self.assertEqual(F.compare({"sha1": ["aa"], "kn": []},
                                   {"sha1": ["bb"], "kn": []})[0], "window_mismatch")

    def test_missing_side_unknown(self):
        self.assertEqual(F.compare({"sha1": [], "kn": []}, {"sha1": ["bb"]})[0], "unknown")


class FileEvidenceTest(unittest.TestCase):
    """_file_evidence 只读 JSON；这里把 fingerprints 换成本地假数据，验证判定与不误伤。"""

    def setUp(self):
        self._orig = F.fingerprints

    def tearDown(self):
        F.fingerprints = self._orig

    @staticmethod
    def _pair(score=0.62, tsim=0.8):
        from modmatch.sources import ModItem
        a = ModItem(source="modrinth", pid="1", slug="a", title="Iris Shaders",
                    description="d", downloads=1, loaders=[], mc_versions=[], categories=[])
        b = ModItem(source="curseforge", pid="2", slug="iris", title="Iris Shaders",
                    description="d", downloads=1, loaders=[], mc_versions=[], categories=[])
        return {"a": a, "b": b, "score": score, "kind": "model",
                "detail": {"title_sim": tsim, "author_sim": 0.0, "desc_sim": 0.6}}

    def test_same_file_promotes_to_one(self):
        F.fingerprints = lambda s, p: {"sha1": ["cc"], "kn": [["iris", 10]]}
        c = matcher._file_evidence([self._pair()])[0]
        self.assertEqual(c["score"], 1.0)
        self.assertEqual(c["kind"], "file")

    def test_same_build_gives_slightly_lower_score(self):
        def fake(s, p):
            return {"sha1": [s], "kn": [["iris", 10]]}
        F.fingerprints = fake
        c = matcher._file_evidence([self._pair()])[0]
        self.assertEqual(c["score"], matcher.FILE_SAME_BUILD)
        self.assertEqual(c["kind"], "file")

    def test_different_build_does_not_change_score(self):
        # 同名但大小不同：这才是"各平台各自编译"的真信号
        F.fingerprints = lambda s, p: {"sha1": [s], "kn": [["iris", 1 if s == "modrinth" else 2]]}
        c = matcher._file_evidence([self._pair()])[0]
        self.assertEqual(c["score"], 0.62)
        self.assertIn("file_mismatch", c)

    def test_identity_pairs_are_skipped(self):
        calls = []
        F.fingerprints = lambda s, p: calls.append((s, p)) or {"sha1": [], "kn": []}
        p = self._pair()
        p["kind"] = "slug"
        matcher._file_evidence([p])
        self.assertEqual(calls, [])            # 已有确定性证据的不再发请求

    def test_low_score_pairs_skipped(self):
        calls = []
        F.fingerprints = lambda s, p: calls.append((s, p)) or {"sha1": [], "kn": []}
        matcher._file_evidence([self._pair(score=0.10, tsim=0.2)])
        self.assertEqual(calls, [])


if __name__ == "__main__":
    unittest.main()
