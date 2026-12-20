"""附加标记不该参与"差异词相似度"。"""
import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch.features import profile, relation
from modmatch.sources import ModItem


def it(t):
    return ModItem(source="x", pid="1", slug=t.lower().replace(" ", "-"), title=t,
                   authors=[], description="", loaders=[], mc_versions=[], categories=[])


class RelationAddonMarkerTest(unittest.TestCase):
    def test_two_different_carpet_addons_are_siblings(self):
        r = relation(profile(it("Carpet Sky Additionals")), profile(it("Carpet Takeneko Addition")))
        self.assertEqual(r[0], "sibling")

    def test_plural_variant_is_not_sibling(self):
        self.assertIsNone(relation(profile(it("Sodium Extra")), profile(it("Sodium Extras"))))

    def test_plain_addon_still_addon(self):
        self.assertEqual(relation(profile(it("Sodium")), profile(it("Sodium Extra")))[0], "addon")
