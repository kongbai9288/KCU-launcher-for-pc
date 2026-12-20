"""下载上限：图片 8MB、jar 40MB，两条不能串。"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import guard as G


class FakeResp:
    def __init__(self, body, cl=None):
        self._body = body
        self.headers = {"Content-Length": str(len(body) if cl is None else cl)}

    def read(self, n=None):
        return self._body if n is None else self._body[:n]


class LimitTest(unittest.TestCase):
    def test_jar_sized_body_allowed_when_budget_is_jar(self):
        body = b"x" * (9 << 20)                     # 9MB，比图片上限大一截
        data = G.read_capped(FakeResp(body), max_bytes=40 << 20)
        self.assertEqual(len(data), len(body))

    def test_jar_sized_body_rejected_by_image_budget(self):
        with self.assertRaises(G.BudgetExceeded):
            G.read_capped(FakeResp(b"x" * (9 << 20)))

    def test_declared_length_over_budget_rejected_early(self):
        with self.assertRaises(G.BudgetExceeded):
            G.read_capped(FakeResp(b"", cl=10 << 20), max_bytes=8 << 20)
