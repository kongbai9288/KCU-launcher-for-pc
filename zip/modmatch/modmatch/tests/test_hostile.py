"""敌意输入：假设某个来源被渗透、平台数据是伪造的、结果文件被本地改过。

这不是"容错测试"，是"信任边界测试"：每一条都在问"如果对方是敌意的，我们会怎样"。
"""
import io
import json
import os
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from PIL import Image

from modmatch import compat, guard as G, integrity as I, sanitize as S
from modmatch.sources import ModItem, Modrinth, _int, sanitize_item


def mk(source, slug, title, **kw):
    return ModItem(source=source, pid=kw.pop("pid", source + slug), slug=slug,
                   title=title, description=kw.pop("desc", "d"), authors=["a"],
                   downloads=1, url="https://modrinth.com/mod/x", icon_url="", **kw)


class TestTextHostile(unittest.TestCase):
    def test_bidi_override_stripped(self):
        """U+202E 能让界面把 Sodium 显示成倒序，用于伪装成另一个模组。"""
        t, flags = S.clean_text("Sod\u202eium")
        self.assertNotIn("\u202e", t)
        self.assertIn("bidi", flags)

    def test_zero_width_stripped(self):
        t, flags = S.clean_text("So\u200bdi\u200bum")
        self.assertEqual(t, "Sodium")
        self.assertIn("zero", flags)

    def test_html_stripped(self):
        t, flags = S.clean_text("<img src=x onerror=alert(1)>Sodium")
        self.assertNotIn("<", t)
        self.assertIn("tag", flags)

    def test_control_and_truncate(self):
        t, flags = S.clean_text("a\x00b\x1fc" + "x" * 900)
        self.assertNotIn("\x00", t)
        self.assertIn("truncated", flags)
        self.assertLessEqual(len(t), S.MAX_TEXT)

    def test_non_string_input(self):
        for v in (None, 123, {"a": 1}, ["x"]):
            t, _ = S.clean_text(v)
            self.assertIsInstance(t, str)


class TestUrlHostile(unittest.TestCase):
    def test_blocked_schemes(self):
        for u in ("javascript:alert(1)", "data:text/html,<script>", "file:///etc/passwd",
                  "ftp://x/y"):
            self.assertIsNone(S.safe_url(u)[0], u)

    def test_blocked_hosts(self):
        for u in ("https://127.0.0.1/a", "https://169.254.169.254/latest/meta-data",
                  "https://evil.example/x", "https://localhost:8443/x"):
            self.assertIsNone(S.safe_url(u)[0], u)

    def test_userinfo_trick(self):
        """https://modrinth.com@evil.com/ 视觉上像 modrinth，实际是 evil.com。"""
        self.assertIsNone(S.safe_url("https://modrinth.com@evil.com/x")[0])

    def test_crlf_injection(self):
        self.assertIsNone(S.safe_url("https://modrinth.com/x\r\nHost: evil")[0])

    def test_allowed(self):
        for u in ("https://modrinth.com/mod/sodium",
                  "https://cdn.modrinth.com/data/x/icon.webp",
                  "https://media.forgecdn.net/avatars/x.gif"):
            self.assertEqual(S.safe_url(u)[1], "ok", u)

    def test_extra_host_registration(self):
        S.allow_host("mods.kbs.example")
        self.assertEqual(S.safe_url("https://mods.kbs.example/api/x")[1], "ok")


class TestIngestHostile(unittest.TestCase):
    def test_modrinth_item_sanitized(self):
        it = Modrinth._to_item({
            "project_id": "X", "slug": "so\u202edium", "title": "So\u200bdi<b>um</b>",
            "author": "a", "icon_url": "javascript:alert(1)",
            "downloads": "1e309", "description": "z" * 20000})
        self.assertNotIn("\u202e", it.slug)
        self.assertNotIn("<", it.title)
        self.assertEqual(it.icon_url, "")
        self.assertEqual(it.downloads, 0)

    def test_int_hardening(self):
        for bad in ("abc", None, float("nan"), float("inf"), -5, 10 ** 40):
            self.assertIsInstance(_int(bad), int)
        self.assertEqual(_int(-5), 0)

    def test_hash_dict_garbage(self):
        it = mk("modrinth", "s", "S")
        it.hashes = "not-a-dict"
        sanitize_item(it)
        self.assertEqual(it.hashes, {})


class TestResourceGuard(unittest.TestCase):
    def test_image_bomb_by_pixels(self):
        im = Image.new("1", (9000, 9000))          # 81MP，压缩后很小
        b = io.BytesIO()
        im.save(b, "PNG")
        ok, why = G.check_image_bytes(b.getvalue())
        self.assertFalse(ok)
        self.assertTrue(why.startswith("too-many-pixels"), why)

    def test_image_too_big_bytes(self):
        ok, why = G.check_image_bytes(b"x" * (G.MAX_IMAGE_BYTES + 1))
        self.assertFalse(ok)
        self.assertEqual(why, "too-big")

    def test_many_frames(self):
        frames = [Image.new("RGB", (32, 32), (i % 255, 0, 0)) for i in range(G.MAX_FRAMES + 5)]
        b = io.BytesIO()
        frames[0].save(b, "GIF", save_all=True, append_images=frames[1:], duration=20, loop=0)
        ok, why = G.check_image_bytes(b.getvalue())
        self.assertFalse(ok)

    def test_pair_budget(self):
        with self.assertRaises(G.BudgetExceeded):
            G.check_pairs(5000, 5000)

    def test_ssrf_targets(self):
        for u in ("http://api.curseforge.com/x", "https://10.0.0.5/x",
                  "https://[::1]/x", "https://192.168.1.1/x"):
            self.assertFalse(G.check_url_target(u)[0], u)


class TestIntegrity(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        os.makedirs(os.path.join(self.tmp, "train"))
        os.makedirs(os.path.join(self.tmp, "data"))
        self._paths = (I.WEIGHTS, I.ALIAS, I.SEAL)
        I.WEIGHTS = os.path.join(self.tmp, "train", "weights.json")
        I.ALIAS = os.path.join(self.tmp, "data", "alias_map.json")
        I.SEAL = os.path.join(self.tmp, "train", "INTEGRITY.json")

    def tearDown(self):
        I.WEIGHTS, I.ALIAS, I.SEAL = self._paths
        shutil.rmtree(self.tmp)

    def _write(self, w, alias=None):
        with open(I.WEIGHTS, "w") as f:
            json.dump(w, f)
        with open(I.ALIAS, "w") as f:
            json.dump(alias or {"groups": [["modrinth:a", "curseforge:a"]]}, f)

    def test_weight_tamper_detected(self):
        from modmatch import features as F
        feats = list(F.FEATURES)
        w = {"features": feats, "w": [1.0] * len(feats),
             "mean": [0.5] * len(feats), "std": [0.2] * len(feats), "b": 0.0}
        self._write(w)
        I.seal()
        ok, rep = I.verify()
        self.assertTrue(ok, rep)
        w["w"][0] = 2.5              # 悄悄改权重（仍在合理范围内），只能靠摘要发现
        self._write(w)
        ok, rep = I.verify()
        self.assertFalse(ok)
        self.assertTrue(any("摘要" in p for p in rep["problems"]))

    def test_wild_weight_rejected_even_if_unsealed(self):
        w = {"features": ["title_sim"], "w": [40.0], "mean": [0.5], "std": [0.2], "b": 0.0}
        self._write(w)
        with self.assertRaises(I.IntegrityError):
            I.check_model(w, ["title_sim"])

    def test_dimension_mismatch_rejected(self):
        w = {"features": ["a", "b"], "w": [1.0], "mean": [0.5, 0.5], "std": [0.2, 0.2]}
        with self.assertRaises(I.IntegrityError):
            I.check_model(w)

    def test_alias_duplicate_entry(self):
        with self.assertRaises(I.IntegrityError):
            I.check_alias({"groups": [["modrinth:a", "curseforge:a"],
                                     ["modrinth:a", "curseforge:b"]]})

    def test_alias_singleton_rejected(self):
        with self.assertRaises(I.IntegrityError):
            I.check_alias({"groups": [["modrinth:a"]]})


class TestResultTamper(unittest.TestCase):
    def base(self):
        e = [{"title": "Sodium", "confidence": 1.0, "method": "auto", "evidence": [],
              "sources": [{"source": "modrinth", "id": "a", "slug": "sodium",
                           "title": "Sodium", "url": "https://modrinth.com/mod/sodium",
                           "downloads": 10},
                          {"source": "curseforge", "id": "b", "slug": "sodium",
                           "title": "Sodium", "url": "https://www.curseforge.com/x",
                           "downloads": 5}]}]
        from modmatch import output
        return output.build("sodium", e, sources=["modrinth"])

    def test_clean_passes(self):
        self.assertEqual(compat.check(self.base()), [])

    def test_duplicate_source_detected(self):
        res = self.base()
        res["entries"][0]["offers"][1] = dict(res["entries"][0]["offers"][0],
                                              downloads=1)
        self.assertTrue(any("两次" in b for b in compat.check(res)))

    def test_javascript_url_detected(self):
        res = self.base()
        res["entries"][0]["offers"][0]["url"] = "javascript:alert(1)"
        self.assertTrue(compat.check(res))

    def test_bad_confidence_detected(self):
        res = self.base()
        res["entries"][0]["confidence"] = 9
        self.assertTrue(any("confidence" in b for b in compat.check(res)))


if __name__ == "__main__":
    unittest.main()
