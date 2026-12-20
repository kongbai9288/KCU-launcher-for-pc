"""下载源聚合层：离线单测（不联网）。"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import mirror


class TestChain(unittest.TestCase):
    def setUp(self):
        self._old = os.environ.get("MODMATCH_MIRRORS")

    def tearDown(self):
        if self._old is None:
            os.environ.pop("MODMATCH_MIRRORS", None)
        else:
            os.environ["MODMATCH_MIRRORS"] = self._old

    def test_default_chain(self):
        os.environ.pop("MODMATCH_MIRRORS", None)
        self.assertEqual([n for n, _ in mirror.chain()],
                         ["cf-api", "cf-api-post", "mr-api"])

    def test_custom_template(self):
        os.environ["MODMATCH_MIRRORS"] = "cf-api,custom:https://mirror.kbs.local/files/{path}/{fileName}"
        chain = mirror.chain()
        self.assertEqual(chain[-1][0], "custom:mirror.kbs.local")

    def test_bad_custom_ignored(self):
        os.environ["MODMATCH_MIRRORS"] = "custom:http://insecure/{path},cf-api"
        self.assertEqual([n for n, _ in mirror.chain()], ["cf-api"], "非 https 的自定义源要丢掉")

    def test_path_of(self):
        self.assertEqual(mirror._path_of(8907966), "8907/966")
        self.assertEqual(mirror._path_of(123), "0/123")


class TestOrdering(unittest.TestCase):
    def setUp(self):
        self._old = os.environ.get("MODMATCH_MIRRORS")
        os.environ["MODMATCH_MIRRORS"] = "cf-api,cf-api-post"
        self._cache = mirror._load_cache

    def tearDown(self):
        mirror._load_cache = self._cache
        if self._old is None:
            os.environ.pop("MODMATCH_MIRRORS", None)
        else:
            os.environ["MODMATCH_MIRRORS"] = self._old

    def test_plan_follows_health(self):
        """失败率高的源排后面，成功的按耗时排。"""
        mirror._load_cache = lambda: {"health": {
            "cf-api": {"ok": 10, "fail": 0, "ms": 800},
            "cf-api-post": {"ok": 1, "fail": 9, "ms": 100},
        }}
        self.assertEqual([n for n, _ in mirror._plan("curseforge")],
                         ["cf-api", "cf-api-post"])

    def test_plan_defaults_to_config_order(self):
        mirror._load_cache = lambda: {}
        self.assertEqual([n for n, _ in mirror._plan("curseforge")],
                         ["cf-api", "cf-api-post"])

    def test_race_off_by_default(self):
        self.assertEqual(os.environ.get("MODMATCH_MIRROR_RACE"), None)


class TestCandidates(unittest.TestCase):
    def test_file_url_only_when_present(self):
        self.assertEqual(mirror._candidates("curseforge", "curseforge-file-url",
                                            cf_file={"downloadUrl": None}), [])
        self.assertEqual(mirror._candidates("curseforge", "curseforge-file-url",
                                            cf_file={"downloadUrl": "https://x/a.jar"}),
                         ["https://x/a.jar"])

    def test_custom_expansion(self):
        tpl = "https://mirror.example.com/files/{path}/{fileName}"
        got = mirror._candidates("curseforge", tpl,
                                 cf_file={"id": 8907966, "fileName": "a b.jar"})
        self.assertEqual(got, ["https://mirror.example.com/files/8907/966/a%20b.jar"])

    def test_custom_needs_file(self):
        self.assertEqual(mirror._candidates("curseforge", "https://m/{fileName}", cf_file={}), [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
