"""v1 模板兼容测试：旧格式能不能被现在读、现在的东西会不会读错、旧解析器会不会瞎读。

这是"以后升级格式别把启动器搞坏"的回归网。
"""
import json
import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import compat, output
from modmatch.matcher import load_model
from modmatch.sources import ModItem

# ---- 真实的 v1 结果形状：没有 schema，用 method，没有 offers/actions/status_text ----
V1 = {
    "query": "sodium",
    "sources": [{"source": "modrinth", "count": 2}, {"source": "curseforge", "count": 2}],
    "items": [
        {"title": "Sodium", "confidence": 0.99, "method": "auto",
         "evidence": [{"feature": "slug_sim", "value": 1.0},
                      {"feature": "title_sim", "value": 1.0}],
         "sources": [
             {"source": "modrinth", "id": "AANobbMI", "slug": "sodium", "title": "Sodium",
              "url": "https://modrinth.com/mod/sodium", "downloads": 259697248,
              "icon_url": "https://cdn/x.webp"},
             {"source": "curseforge", "id": "394468", "slug": "sodium", "title": "Sodium",
              "url": "https://www.curseforge.com/minecraft/mc-mods/sodium",
              "downloads": 168702029, "icon_url": None}]},
        {"title": "Sodium Shadowy Path Blocks", "confidence": 1.0, "method": "single",
         "evidence": [],
         "sources": [{"source": "modrinth", "id": "x", "slug": "sodium-shadowy-path-blocks",
                      "title": "Sodium Shadowy Path Blocks", "url": "https://m/x",
                      "downloads": 1200000}]},
    ],
}

V1_TEXT = """查询 'sodium' ｜ Modrinth 2 条 ｜ CurseForge 2 条 ｜ 合并后 2 条

 1. [已合并 0.99] Sodium
    来源 modrinth:sodium + curseforge:sodium
    依据 slug_sim=1.00, title_sim=1.00, author_sim=1.00
 2. [单独 1.00] Sodium Shadowy Path Blocks
    来源 modrinth:sodium-shadowy-path-blocks
"""

V1_LINE = re.compile(r"^\s*\d+\.\s*\[(已合并|疑似|单独)\s+([0-9.]+)\]\s*(.+)$")


def items():
    return [
        ModItem(source="modrinth", pid="AANobbMI", slug="sodium", title="Sodium",
                authors=["jellysquid3"], description="rendering engine",
                downloads=259697248, loaders=["fabric"], mc_versions=["1.20.1"],
                categories=["optimization"], url="https://modrinth.com/mod/sodium"),
        ModItem(source="curseforge", pid="394468", slug="sodium", title="Sodium",
                authors=["JellySquid"], description="rendering optimization",
                downloads=168702029, loaders=[], mc_versions=["1.20.1"],
                categories=["performance"], url="https://www.curseforge.com/minecraft/mc-mods/sodium"),
    ]


class TestV1Read(unittest.TestCase):
    def test_detect_legacy(self):
        self.assertEqual(compat.detect(V1), "legacy/v1")

    def test_upgrade_statuses(self):
        res, notes = compat.load(V1)
        self.assertEqual(res["schema"], compat.SCHEMA)
        self.assertEqual([e["status"] for e in res["entries"]], ["merged", "single"])
        self.assertEqual(notes, [])

    def test_upgrade_offers(self):
        res, _ = compat.load(V1)
        e = res["entries"][0]
        self.assertEqual(len(e["offers"]), 2)
        # 下载量高的排在前面 -> primary
        self.assertEqual(e["primary"]["source"], "modrinth")
        self.assertEqual(e["source_count"], 2)
        self.assertTrue(e["actions"]["can_pick_source"])
        self.assertTrue(e["actions"]["can_split"])

    def test_upgrade_evidence_label(self):
        res, _ = compat.load(V1)
        ev = res["entries"][0]["evidence"]
        self.assertEqual(ev[0]["feature"], "slug_identity")   # slug_sim 被规范化
        self.assertEqual(ev[0]["label"], "项目标识一致")

    def test_upgrade_single_offer(self):
        res, _ = compat.load(V1)
        e = res["entries"][1]
        self.assertEqual(len(e["offers"]), 1)
        self.assertFalse(e["actions"]["can_pick_source"])
        self.assertFalse(e["actions"]["can_split"])

    def test_upgrade_is_idempotent(self):
        res, _ = compat.load(V1)
        again, notes = compat.load(json.dumps(res))
        self.assertEqual(again, res)
        self.assertEqual(notes, [])

    def test_unknown_method(self):
        bad = {"items": [{"title": "X", "method": "maybe",
                          "sources": [{"source": "modrinth", "slug": "x"}]}]}
        res, notes = compat.load(bad)
        self.assertEqual(res["entries"][0]["status"], "single")
        self.assertTrue(any("method" in n for n in notes))

    def test_no_sources(self):
        bad = {"items": [{"title": "X", "method": "auto"}]}
        res, notes = compat.load(bad)
        self.assertEqual(res["entries"][0]["offers"][0]["source"], "unknown")
        self.assertTrue(notes)

    def test_entries_key_alias(self):
        d = {"entries": V1["items"]}
        res, _ = compat.load(d)
        self.assertEqual(len(res["entries"]), 2)


class TestFutureVersion(unittest.TestCase):
    def test_future_major_refused(self):
        with self.assertRaises(compat.UnsupportedSchema):
            compat.load({"schema": "modmatch.result/2", "entries": []})

    def test_garbage_refused(self):
        with self.assertRaises(compat.UnsupportedSchema):
            compat.load({"hello": 1})

    def test_not_object(self):
        with self.assertRaises(compat.UnsupportedSchema):
            compat.load([1, 2, 3])


class TestCurrentOutput(unittest.TestCase):
    def test_current_roundtrip(self):
        model = load_model()
        entries = [
            {"title": "Sodium", "confidence": 1.0, "method": "auto", "evidence": [],
             "sources": [{"source": "modrinth", "id": "a", "slug": "sodium",
                          "title": "Sodium", "url": "https://modrinth.com/mod/sodium", "downloads": 100},
                         {"source": "curseforge", "id": "b", "slug": "sodium",
                          "title": "Sodium", "url": "https://www.curseforge.com/minecraft/mc-mods/sodium", "downloads": 50}]},
            {"title": "Alone", "confidence": 1.0, "method": "single", "evidence": [],
             "sources": [{"source": "modrinth", "id": "c", "slug": "alone",
                          "title": "Alone", "url": "https://modrinth.com/mod/alone", "downloads": 1}]},
        ]
        res = output.build("sodium", entries, sources=[{"source": "modrinth", "count": 2}],
                           model_meta=(model.get("meta") or {}))
        self.assertEqual(compat.check(res), [])
        back, notes = compat.load(json.dumps(res))
        self.assertEqual(back, res)
        self.assertEqual(notes, [])

    def test_check_catches_bad_single(self):
        res = {"schema": compat.SCHEMA, "entries": [
            {"id": "e1", "status": "single", "offers": [{"source": "a"}, {"source": "b"}],
             "primary": {"source": "a"}, "source_count": 2, "actions": {}}]}
        bad = compat.check(res)
        self.assertTrue(any("single 却有多个来源" in b for b in bad))
        self.assertTrue(any("actions" in b for b in bad))

    def test_check_rejects_missing_offers(self):
        res = {"schema": compat.SCHEMA, "entries": [{"id": "e1", "status": "single"}]}
        self.assertTrue(compat.check(res))


class TestLegacyTextIsFragile(unittest.TestCase):
    """v1 的文本模板靠方括号标签解析，一旦格式改了就只能静默读到 0 条。

    这不是要修文本，而是用测试钉住"文本不可作为机器接口"这个结论：
    启动器必须读 JSON + schema，不能正则爬文本。
    """

    def test_v1_text_parses(self):
        rows = [m.groups() for m in map(V1_LINE.match, V1_TEXT.splitlines()) if m]
        self.assertEqual(len(rows), 2)
        self.assertEqual(rows[0][0], "已合并")

    def test_current_text_breaks_v1_parser(self):
        entries = [{"title": "Sodium", "confidence": 1.0, "method": "auto", "evidence": [],
                    "sources": [{"source": "modrinth", "id": "a", "slug": "sodium",
                                 "title": "Sodium", "url": "https://modrinth.com/mod/sodium", "downloads": 100},
                                {"source": "curseforge", "id": "b", "slug": "sodium",
                                 "title": "Sodium", "url": "https://www.curseforge.com/minecraft/mc-mods/sodium", "downloads": 50}]}]
        text = output.render_text(output.build("sodium", entries))
        rows = [m for m in map(V1_LINE.match, text.splitlines()) if m]
        self.assertEqual(rows, [], "当前文本已不含 v1 的 [已合并 0.99] 标记，旧正则只能读到 0 条")
        self.assertIn("● 已合并", text)


if __name__ == "__main__":
    unittest.main()
