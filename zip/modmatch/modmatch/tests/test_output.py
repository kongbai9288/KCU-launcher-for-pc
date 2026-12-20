"""输出格式与别名层的单测。"""
import json
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import output as O
from modmatch import sources as S
from modmatch.matcher import alias_shortcut, ALIAS_PATH, load_alias


def mk(source, slug, title="", **kw):
    return S.ModItem(source=source, pid="%s:%s" % (source, slug), slug=slug,
                     title=title or slug, **kw)


def entries():
    return [
        {"title": "Sodium", "confidence": 0.9912, "method": "auto",
         "evidence": [{"feature": "slug_identity", "value": 1.0},
                      {"feature": "icon_sim", "value": 0.94}],
         "sources": [
             {"source": "modrinth", "id": "AANobbMI", "slug": "sodium", "title": "Sodium",
              "url": "https://modrinth.com/mod/sodium", "downloads": 259697248,
              "icon_url": "https://cdn/x.png", "modid": "", "hashes": {}},
             {"source": "curseforge", "id": "394468", "slug": "sodium", "title": "Sodium",
              "url": "https://www.curseforge.com/minecraft/mc-mods/sodium", "downloads": 168690521,
              "icon_url": "https://media/y.png", "modid": "", "hashes": {}}]},
        {"title": "Sodium Shadowy Path Blocks", "confidence": 1.0, "method": "single",
         "evidence": [],
         "sources": [{"source": "modrinth", "id": "x1", "slug": "sodium-shadowy-path-blocks",
                      "title": "Sodium Shadowy Path Blocks", "url": None, "downloads": 0,
                      "icon_url": None, "modid": "", "hashes": {}}]},
    ]


class TestOutput(unittest.TestCase):
    def test_schema_shape(self):
        r = O.build("sodium", entries(),
                    sources=[{"id": "modrinth", "source": "Modrinth", "count": 1, "status": "ok"},
                             {"id": "curseforge", "source": "CurseForge", "count": 1, "status": "ok"}],
                    model_meta={"version": "1.0-logreg", "valid": {"acc": 0.97}})
        self.assertEqual(r["schema"], "modmatch.result/1")
        self.assertEqual(r["query"], "sodium")
        e = r["entries"][0]
        self.assertEqual(e["id"], "e1")
        self.assertEqual(e["status"], "merged")
        self.assertEqual(e["status_text"], "已合并")
        self.assertEqual(e["source_count"], 2)
        self.assertTrue(e["actions"]["can_pick_source"])
        self.assertTrue(e["actions"]["can_download"])
        # offers 按下载量降序，primary 是第一条
        self.assertEqual([o["source"] for o in e["offers"]], ["modrinth", "curseforge"])
        self.assertEqual(e["primary"]["source"], "modrinth")
        # 依据带中文文案
        self.assertEqual(e["evidence"][0]["label"], "项目标识一致")

    def test_single_has_offer_and_no_split(self):
        r = O.build("q", entries()[1:])
        e = r["entries"][0]
        self.assertEqual(e["status"], "single")
        self.assertEqual(len(e["offers"]), 1)
        self.assertFalse(e["actions"]["can_split"])
        self.assertFalse(e["actions"]["can_download"])   # url 为 None
        self.assertIsNone(e["offers"][0]["url"])         # 字段存在但为 null

    def test_suspect_is_splittable(self):
        es = entries()
        es[0]["method"] = "suspect"
        es[0]["confidence"] = 0.61
        r = O.build("q", es)
        self.assertEqual(r["entries"][0]["status"], "suspect")
        self.assertTrue(r["entries"][0]["actions"]["can_split"])

    def test_json_serialisable(self):
        r = O.build("q", entries())
        self.assertIsInstance(json.dumps(r, ensure_ascii=False), str)

    def test_render_text_and_md(self):
        r = O.build("sodium", entries(),
                    sources=[{"id": "modrinth", "source": "Modrinth", "count": 2, "status": "ok"}])
        t = O.render_text(r)
        self.assertIn("合并后 2 条", t)
        self.assertIn("●", t)
        self.assertIn("○", t)
        md = O.render_markdown(r)
        self.assertIn("| # | 状态 |", md)
        self.assertIn("已合并", md)


class TestAlias(unittest.TestCase):
    def test_alias_hits(self):
        a = mk("modrinth", "rpl")
        b = mk("curseforge", "ritchies-projectile-library")
        self.assertTrue(alias_shortcut(a, b))

    def test_alias_misses(self):
        self.assertFalse(alias_shortcut(mk("modrinth", "sodium"),
                                        mk("curseforge", "sodium-extra")))
        self.assertFalse(alias_shortcut(mk("modrinth", "nope"), mk("curseforge", "nope")))

    def test_alias_cross_group_never_matches(self):
        m = load_alias()
        groups = {v for v in m.values()}
        self.assertGreater(len(groups), 1)
        a = mk("modrinth", "bookshelf-lib")     # 属于组 A
        b = mk("curseforge", "selene")          # 属于组 B
        self.assertFalse(alias_shortcut(a, b))


if __name__ == "__main__":
    unittest.main(verbosity=2)
