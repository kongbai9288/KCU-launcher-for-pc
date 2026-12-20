"""非模组类型的内容指纹：材质包 / 光影包 / 世界 / 整合包。"""
import gzip
import json
import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import content as C


def nbt_str(s):
    b = s.encode("utf-8")
    return struct.pack(">H", len(b)) + b


def make_level_dat(name):
    """最小的 level.dat：根 Compound → Data → LevelName。"""
    body = b"\x0a" + nbt_str("Data")
    body += b"\x08" + nbt_str("LevelName") + nbt_str(name)
    body += b"\x00"                       # Data 结束
    body += b"\x00"                       # 根结束
    root = b"\x0a" + nbt_str("") + body
    return gzip.compress(root)


class PackTest(unittest.TestCase):
    def test_string_description(self):
        m = C._pack_ids(json.dumps({"pack": {"pack_format": 15, "description": "Faithful 32x"}}))
        self.assertEqual(m["ids"], ["packtext:faithful 32x"])
        self.assertEqual(m["pack_format"], 15)

    def test_text_component_description(self):
        m = C._pack_ids(json.dumps({"pack": {"pack_format": 9,
                                             "description": {"text": "Stay True"}}}))
        self.assertEqual(m["ids"], ["packtext:stay true"])

    def test_description_list(self):
        m = C._pack_ids(json.dumps({"pack": {"pack_format": 9,
                                             "description": [{"text": "Bare "}, {"text": "Bones"}]}}))
        self.assertEqual(m["ids"], ["packtext:bare bones"])

    def test_pack_format_does_not_change_identity(self):
        a = C._pack_ids(json.dumps({"pack": {"pack_format": 9, "description": "Same Pack"}}))
        b = C._pack_ids(json.dumps({"pack": {"pack_format": 22, "description": "Same Pack"}}))
        self.assertEqual(a["ids"], b["ids"])       # 版本号不同不影响"是不是同一件"

    def test_empty_description_gives_no_id(self):
        self.assertEqual(C._pack_ids(json.dumps({"pack": {"pack_format": 9}}))["ids"], [])


class ShaderTest(unittest.TestCase):
    NAMES = ["shaders/", "shaders/final.fsh", "shaders/composite.vsh",
             "shaders/lib/util.glsl", "assets/readme.txt"]

    def test_same_files_same_signature(self):
        a = C._shader_ids(list(self.NAMES))
        b = C._shader_ids(list(reversed(self.NAMES)))
        self.assertEqual(a["ids"], b["ids"])

    def test_different_files_different_signature(self):
        a = C._shader_ids(self.NAMES)
        b = C._shader_ids(self.NAMES[:-1] + ["shaders/other.fsh"])
        self.assertNotEqual(a["ids"], b["ids"])

    def test_too_few_files_no_evidence(self):
        self.assertEqual(C._shader_ids(["shaders/a.fsh"])["ids"], [])


class WorldTest(unittest.TestCase):
    def test_level_name(self):
        m = C._world_ids(make_level_dat("Forest and Fields"))
        self.assertEqual(m["ids"], ["world:forest and fields"])

    def test_default_name_is_not_identity(self):
        self.assertEqual(C._world_ids(make_level_dat("world"))["ids"], [])

    def test_broken_blob(self):
        self.assertEqual(C._world_ids(b"\x00\x01garbage")["ids"], [])


class ModpackTest(unittest.TestCase):
    def _cf(self, names):
        return json.dumps({"manifestType": "minecraftModpack",
                           "files": [{"name": n} for n in names]})

    def _mr(self, paths):
        return json.dumps({"formatVersion": 1, "files": [{"path": p} for p in paths]})

    def test_cf_and_mr_lists_comparable(self):
        a = C._modpack_ids(self._cf(["sodium-0.5.8.jar", "create-6.0.10.jar", "jei-1.20.1.jar"]))
        b = C._modpack_ids(self._mr(["mods/sodium-0.5.8.jar", "mods/create-6.0.10.jar",
                                     "mods/jei-1.20.1.jar"]))
        self.assertEqual(a["ids"], b["ids"])
        self.assertEqual(C.verdict("modpack", a, b)[0], "same")

    def test_different_packs_differ(self):
        a = C._modpack_ids(self._cf(["sodium-1.jar", "create-1.jar", "jei-1.jar"]))
        b = C._modpack_ids(self._cf(["rlcraft-1.jar", "ice-1.jar", "fire-1.jar"]))
        self.assertEqual(C.verdict("modpack", a, b)[0], "different")

    def test_short_list_is_unknown(self):
        a = C._modpack_ids(self._cf(["only.jar"]))
        self.assertEqual(C.verdict("modpack", a, a)[0], "unknown")


class VerdictTest(unittest.TestCase):
    def test_pack_same_and_diff(self):
        a = {"ids": ["packtext:x"]}
        self.assertEqual(C.verdict("resourcepack", a, a)[0], "same")
        self.assertEqual(C.verdict("resourcepack", a, {"ids": ["packtext:y"]})[0], "different")

    def test_missing_side_is_unknown(self):
        self.assertEqual(C.verdict("shader", {"ids": []}, {"ids": ["x"]})[0], "unknown")

    def test_mod_uses_intersection(self):
        self.assertEqual(C.verdict("mod", {"ids": ["sodium"]}, {"ids": ["sodium"]})[0], "same")
        self.assertEqual(C.verdict("mod", {"ids": ["sodium"]}, {"ids": ["iris"]})[0], "different")


if __name__ == "__main__":
    unittest.main()
