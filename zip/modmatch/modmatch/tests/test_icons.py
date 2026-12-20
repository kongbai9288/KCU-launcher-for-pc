"""动图图标：不能被当成"两个不同图标"，也不能被当成"一模一样"。

测法全离线：用 PIL 现场造 PNG / GIF，直接喂 icons.hash_bytes。
"""
import io
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from PIL import Image, ImageDraw

from modmatch import icons


def png(color=(30, 60, 90), bar=True):
    im = Image.new("RGB", (64, 64), (255, 255, 255))
    d = ImageDraw.Draw(im)
    d.rectangle([8, 8, 55, 55], fill=color)
    if bar:
        d.rectangle([8, 46, 55, 55], fill=(255, 255, 255))
    b = io.BytesIO()
    im.save(b, "PNG")
    return b.getvalue()


def gif(frames, size=(64, 64)):
    """frames: [color, ...] —— 每帧一张纯色块，帧间差别可控。"""
    imgs = []
    for c in frames:
        im = Image.new("RGB", size, (255, 255, 255))
        d = ImageDraw.Draw(im)
        d.rectangle([8, 8, 55, 55], fill=c)
        imgs.append(im)
    b = io.BytesIO()
    imgs[0].save(b, "GIF", save_all=True, append_images=imgs[1:], duration=100, loop=0)
    return b.getvalue()


class TestAnimated(unittest.TestCase):
    def test_static(self):
        h, why = icons.hash_bytes(png())
        self.assertIsInstance(h, int)
        self.assertEqual(why, "static")

    def test_stable_animation_is_usable(self):
        """轻微闪烁（帧间几乎一样）→ 仍然算，取首帧。"""
        h, why = icons.hash_bytes(gif([(30, 60, 90), (32, 62, 92), (30, 60, 90)]))
        self.assertIsInstance(h, int)
        self.assertEqual(why, "stable-anim")

    def test_unstable_animation_is_unknown(self):
        """帧间差别大 → 不可用，返回 None（上层按未知 0.5 处理）。"""
        h, why = icons.hash_bytes(gif([(10, 10, 10), (240, 240, 240), (0, 120, 255)]))
        self.assertIsNone(h)
        self.assertEqual(why, "unstable-anim")

    def test_sim_with_missing(self):
        h, _ = icons.hash_bytes(png())
        self.assertIsNone(icons.sim(None, h))
        self.assertIsNone(icons.sim(h, None))
        self.assertEqual(icons.sim(h, h), 1.0)

    def test_sim_between_different(self):
        a, _ = icons.hash_bytes(png((0, 0, 0), bar=True))
        b, _ = icons.hash_bytes(png((0, 0, 0), bar=False))
        s = icons.sim(a, b)
        self.assertTrue(0.0 <= s < 1.0)


class TestCache(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.join(os.path.dirname(__file__), "..", "data", "_icontest")
        os.makedirs(self.tmp, exist_ok=True)
        self._old = icons.ICON_DIR
        icons.ICON_DIR = self.tmp
        self.calls = []
        self._fetch = icons.fetch_bytes

    def tearDown(self):
        icons.ICON_DIR = self._old
        icons.fetch_bytes = self._fetch
        for f in os.listdir(self.tmp):
            os.remove(os.path.join(self.tmp, f))
        os.rmdir(self.tmp)

    def test_cached_once(self):
        raw = png()

        def fake(url):
            self.calls.append(url)
            return raw

        icons.fetch_bytes = fake
        h1, why1 = icons.dhash_info("https://example/x.png")
        h2, why2 = icons.dhash_info("https://example/x.png")
        self.assertEqual(len(self.calls), 1, "第二次应命中缓存")
        self.assertEqual(h1, h2)
        self.assertTrue(why2.startswith("cached:"))

    def test_unstable_is_cached_too(self):
        raw = gif([(10, 10, 10), (240, 240, 240)])

        def fake(url):
            self.calls.append(url)
            return raw

        icons.fetch_bytes = fake
        h1, why1 = icons.dhash_info("https://example/anim.gif")
        h2, why2 = icons.dhash_info("https://example/anim.gif")
        self.assertIsNone(h1)
        self.assertIsNone(h2)
        self.assertEqual(len(self.calls), 1, "不可用的结论也要缓存，否则每次都重下")
        self.assertEqual(why1, "unstable-anim")


if __name__ == "__main__":
    unittest.main()
