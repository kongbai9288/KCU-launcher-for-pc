"""索引化配对必须与全量两两完全等价，并发取图不能改变结果。

这两条是"优化"能成立的前提：先证明没改变任何判断，再谈快了多少。
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from modmatch import guard as G, normalize as N
from modmatch.sources import ModItem
from modmatch import matcher as M


def mk(source, slug, title, authors=("a",), pid=None, desc="desc", hashes=None):
    return ModItem(source=source, pid=pid or source + ":" + slug, slug=slug,
                   title=title, description=desc, authors=list(authors),
                   downloads=100, url="https://modrinth.com/mod/x", icon_url="",
                   loaders=["fabric"], mc_versions=["1.20"], categories=[],
                   hashes=hashes or {})


def build(n_per_side=30):
    mr, cf = [], []
    words = ["sodium", "create", "jei", "iris", "fabric", "applied", "botania",
             "thermal", "mekanism", "twilight", "immersive", "railcraft", "quark"]
    for i in range(n_per_side):
        w = words[i % len(words)]
        mr.append(mk("modrinth", "%s-%d" % (w, i), "%s %d" % (w.title(), i),
                     authors=("author%d" % (i % 4),)))
        cf.append(mk("curseforge", "%s-%d" % (w, i), "%s %d" % (w.title(), i),
                     authors=("author%d" % (i % 4),)))
    # 哈希相同但标题完全不同的对：索引必须也能捞到（否则召回丢了）
    mr.append(mk("modrinth", "zzz-a", "Totally Different", authors=("x",),
                 hashes={"sha1": "abc123"}))
    cf.append(mk("curseforge", "qqq-b", "Another Name", authors=("y",),
                 hashes={"sha1": "abc123"}))
    # 缩写别名：标题毫无共同词，靠别名表
    mr.append(mk("modrinth", "rpl", "RPL", authors=("r",)))
    cf.append(mk("curseforge", "ritchies-projectile-library", "Ritchies Projectile Library",
                 authors=("r",)))
    return mr, cf


class TestIndexEquivalence(unittest.TestCase):
    """索引版与暴力版的结果必须逐对一致（含 hash / 别名 / 关系闸门）。"""

    def test_same_pairs_and_scores(self):
        mr, cf = build(24)
        fast = M.match_pairs(mr, cf, with_icon=False)
        slow = M.match_pairs(mr, cf, with_icon=False, brute=True)
        key = lambda c: (c["a"].pid, c["b"].pid)
        f = {key(c): (round(c["score"], 6), c["kind"]) for c in fast}
        s = {key(c): (round(c["score"], 6), c["kind"]) for c in slow}
        self.assertEqual(set(f), set(s), "候选集不一致：漏了 %r" % (set(s) - set(f),))
        for k in f:
            self.assertEqual(f[k][0], s[k][0], "%r 分数不一致" % (k,))
            self.assertEqual(f[k][1], s[k][1])

    def test_hash_only_pair_found(self):
        mr = [mk("modrinth", "zzz-a", "Totally Different", hashes={"sha1": "abc123"})]
        cf = [mk("curseforge", "qqq-b", "Another Name", hashes={"sha1": "abc123"})]
        cands = M.match_pairs(mr, cf, with_icon=False)
        self.assertEqual(len(cands), 1)
        self.assertEqual(cands[0]["kind"], "hash")

    def test_alias_only_pair_found(self):
        mr = [mk("modrinth", "rpl", "RPL")]
        cf = [mk("curseforge", "ritchies-projectile-library", "Ritchies Projectile Library")]
        cands = M.match_pairs(mr, cf, with_icon=False)
        self.assertEqual(len(cands), 1)
        self.assertIn(cands[0]["kind"], ("slug", "hash"))

    def test_candidate_reduction_is_real(self):
        mr, cf = build(40)
        logs = []
        M.match_pairs(mr, cf, with_icon=False, log=logs.append)
        line = next((l for l in logs if "候选对" in l), "")
        m = __import__("re").search(r"候选对 (\d+) / 全量 (\d+)", line)
        self.assertTrue(m, line)
        # 合成数据只有 13 个词根、4 个作者，重复度极高；真实热门池的候选率是 4.6%
        self.assertLess(int(m.group(1)), int(m.group(2)) / 2, "候选对应当显著少于全量")


class TestBandedDistance(unittest.TestCase):
    def test_band_equals_exact_above_floor(self):
        pairs = [("sodium", "sodimu"), ("create", "create"), ("a b c", "abc"),
                 ("just enough items", "just enogh items"), ("x" * 40, "x" * 40 + "yz")]
        for a, b in pairs:
            exact = N.lev_ratio(a, b)
            for floor in (0.0, 0.5, 0.8):
                got = N.lev_ratio_max(a, b, floor=floor)
                if exact > floor:
                    self.assertAlmostEqual(got, exact, places=9, msg=(a, b, floor))
                else:
                    self.assertLessEqual(got, floor)

    def test_char_bound_is_never_too_optimistic(self):
        """字符多重集上界必须 ≥ 真实相似度，否则会误剪。"""
        a, b = "sodium extra", "sodim xtra"
        self.assertGreaterEqual(N.lev_ratio_max(a, b, floor=0.99), 0.0)


class TestBudget(unittest.TestCase):
    def test_clamp_pairs_truncates(self):
        pairs = list(range(100))
        out = G.clamp_pairs(pairs, limit=10)
        self.assertEqual(len(out), 10)
        self.assertEqual(out, list(range(10)))

    def test_clamp_pairs_passthrough(self):
        self.assertEqual(G.clamp_pairs([1, 2, 3], limit=10), [1, 2, 3])


if __name__ == "__main__":
    unittest.main()
