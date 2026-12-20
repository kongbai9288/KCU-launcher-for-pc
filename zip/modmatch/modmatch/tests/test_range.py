"""Range 片段读取：偏移算法必须与整包解析等价。"""
import io
import os
import sys
import unittest
import zipfile

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import jar as J


def make_jar(entries, pad=0):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as zf:
        if pad:
            # 必须用不可压缩的随机字节：全 "x" 会被压成几十字节，测不出"少读"
            zf.writestr(zipfile.ZipInfo("assets/big.bin"), os.urandom(pad),
                        compress_type=zipfile.ZIP_STORED)
        for name, txt in entries.items():
            zf.writestr(name, txt)
    return buf.getvalue()


class FakeNet:
    """把整包当作 HTTP Range 服务器，检查我们到底取了多少字节。"""

    def __init__(self, blob, honor=True):
        self.blob = blob
        self.honor = honor
        self.reads = []

    def __call__(self, url, start, end=None, timeout=None):
        total = len(self.blob)
        if not self.honor:
            self.reads.append((start, end, total))
            return self.blob, False, total
        if start < 0:
            start = max(0, total + start)
        end = total - 1 if end is None else min(end, total - 1)
        if start > end:
            raise ValueError("bad-range")
        self.reads.append((start, end, total))
        return self.blob[start:end + 1], True, total


class RangeTest(unittest.TestCase):
    def setUp(self):
        self._orig = J._range_get

    def tearDown(self):
        J._range_get = self._orig

    def test_fabric_mod_json(self):
        blob = make_jar({"fabric.mod.json": '{"id":"sodium-extra","name":"Sodium Extra"}',
                         "META-INF/MANIFEST.MF": "Manifest-Version: 1.0\n"}, pad=600000)
        net = FakeNet(blob)
        J._range_get = net
        texts, info = J.read_meta_range("https://example.com/a.jar")
        self.assertEqual(J.meta_from_texts(texts)["ids"], ["sodium-extra"])
        self.assertEqual(info["via"], "range")
        self.assertLess(info["bytes"], len(blob))        # 没有整包读

    def test_toml_first_modid(self):
        toml = ('modLoader="javafml"\n[[mods]]\nmodId="create"\n'
                'displayName="Create"\n[[dependencies.create]]\nmodId="minecraft"\n')
        blob = make_jar({"META-INF/mods.toml": toml}, pad=300000)
        J._range_get = FakeNet(blob)
        texts, _ = J.read_meta_range("https://example.com/b.jar")
        self.assertEqual(J.meta_from_texts(texts)["ids"], ["create"])

    def test_zip64_or_missing_eocd_raises(self):
        J._range_get = FakeNet(b"not a zip at all" * 10)
        with self.assertRaises(ValueError):
            J.read_meta_range("https://example.com/c.jar")

    def test_no_range_support_raises(self):
        blob = make_jar({"fabric.mod.json": '{"id":"x"}'}, pad=1000)
        J._range_get = FakeNet(blob, honor=False)
        with self.assertRaises(ValueError) as cm:
            J.read_meta_range("https://example.com/d.jar")
        self.assertIn("range", str(cm.exception))

    def test_reads_are_bounded(self):
        """取片段的总字节数必须远小于整包（这里约 1MB 的包，只该读几十 KB）。"""
        blob = make_jar({"META-INF/neoforge.mods.toml": '[[mods]]\nmodId="neoforge"\n'},
                        pad=1200000)
        net = FakeNet(blob)
        J._range_get = net
        _, info = J.read_meta_range("https://example.com/e.jar")
        total = sum(e - s + 1 for s, e, _ in net.reads)
        self.assertLess(total, len(blob) // 4)
        self.assertGreater(len(net.reads), 1)

    def test_parse_cd_skips_unknown_entries(self):
        data = J._parse_cd(b"PK\x01\x02" + b"\x00" * 44)
        self.assertIsInstance(data, list)

    def test_inflate_stored(self):
        self.assertEqual(J._inflate(b"hello", 0), b"hello")


if __name__ == "__main__":
    unittest.main()
