"""jar 内 metadata 解析：离线，用内存里造的 zip。"""
import io
import json
import os
import sys
import unittest
import zipfile

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import jar


def make_zip(entries):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as zf:
        for name, body in entries.items():
            zf.writestr(name, body)
    return buf.getvalue()


class TestParseMeta(unittest.TestCase):
    def test_fabric(self):
        blob = make_zip({"fabric.mod.json": json.dumps({
            "id": "Sodium", "name": "Sodium", "authors": ["jellysquid3"]}),
            "assets/icon.png": b"x"})
        m = jar.parse_meta(blob)
        self.assertEqual(m["ids"], ["sodium"], "modid 要转小写")
        self.assertEqual(m["loader"], "fabric")
        self.assertIn("jellysquid3", m["authors"])

    def test_forge_toml_first_id_is_own(self):
        toml = 'modLoader="javafml"\n[[mods]]\nmodId="carpet"\nversion="1.0"\n' \
               '[[dependencies.carpet]]\n    modId="minecraft"\n    mandatory=true\n'
        blob = make_zip({"META-INF/mods.toml": toml})
        m = jar.parse_meta(blob)
        self.assertEqual(m["ids"], ["carpet"], "依赖里的 modId 不能被当成自己的")

    def test_mcmod_info(self):
        blob = make_zip({"mcmod.info": json.dumps([{"modid": "BarkCarpets", "name": "Bark Carpets"}])})
        self.assertEqual(jar.parse_meta(blob)["ids"], ["barkcarpets"])

    def test_not_a_zip(self):
        self.assertEqual(jar.parse_meta(b"not a zip")["ids"], [])

    def test_no_metadata(self):
        blob = make_zip({"README.txt": "hello"})
        self.assertEqual(jar.parse_meta(blob)["ids"], [])

    def test_verdict(self):
        same = {"ids": ["sodium"]}
        other = {"ids": ["sodium-extra"]}
        empty = {"ids": []}
        self.assertEqual(jar.verdict(same, same)[0], "same")
        self.assertEqual(jar.verdict(same, other)[0], "different")
        self.assertEqual(jar.verdict(same, empty)[0], "unknown", "一侧拿不到就不下结论")

    def test_verdict_multi_id_intersects(self):
        """一个 jar 里打了多个 modid（bundled）时，有交集就算同一个。"""
        a = {"ids": ["sodium", "sodiumcore"]}
        b = {"ids": ["sodiumcore"]}
        self.assertEqual(jar.verdict(a, b)[0], "same")


if __name__ == "__main__":
    unittest.main(verbosity=2)
