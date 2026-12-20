"""图标感知哈希（dHash 64 位）+ 磁盘缓存。

只缓存哈希，不缓存原图，避免二次分发作者的图片素材。

动图（GIF / 动画 WebP）是个坑：
CurseForge 允许上传 GIF 头像，Modrinth 只给一张静态 webp。同一个模组，
一边是 147 帧的 GIF、另一边是静态图，dHash 取第一帧只能拿到 0.55~0.69 ——
这个区间和"两个毫不相干的图标"重叠（实测无关对均值 0.51、90 分位 0.61）。
所以：

- 帧间几乎不变的动画（如 Clumps，0.98）→ 正常算，动画只是轻微闪烁；
- 帧间变化明显的动画（如 Supplementaries，0.66）→ **判为不可用**，返回 None，
  上层按"未知"处理（0.5），而不是塞一个既不像也不差值的假证据。

多帧"取最大相似度"这条路实测是亏的：真对只从 0.55 抬到 0.56，
无关对的最大值却从 0.78 抬到 0.89 —— 所以不采用。
"""
import hashlib
import json
import os
import time

from . import guard as G
from .sources import ICON_DIR, fetch_bytes

MAX_FRAMES = 3           # 最多取 3 帧（首 / 中 / 尾）
STABLE_INTRA = 0.90      # 帧间最小相似度高于此值，视为"动画只是轻微闪烁"
ERROR_TTL = 3 * 86400    # 确定性失败（404 / 解码失败）3 天后重试
RETRY_TTL = 600          # 暂时性失败（超时 / 429 / 5xx）10 分钟后重试，别把抖动画成永久
ICON_WORKERS = int(os.environ.get("MODMATCH_ICON_WORKERS") or 16)
CACHE_VER = 3   # v1/v2 是"只看首帧"算出来的，动图那批是错的，直接作废重算


def also_reason(why):
    """把体检结论映射成图标侧的 why，便于和动图判定区分开。"""
    if why.startswith("too-many-frames"):
        return "many-frames"
    if why in ("too-big", "too-many-pixels", "empty", "too-small"):
        return "bad-image"
    return "error"


def _path(url):
    return os.path.join(ICON_DIR, hashlib.sha1(url.encode()).hexdigest() + ".h")


def _bits(img):
    from PIL import Image
    img = img.convert("L").resize((9, 8), Image.LANCZOS)
    px = list(img.getdata())
    b = 0
    for row in range(8):
        for col in range(8):
            b = (b << 1) | (1 if px[row * 9 + col] > px[row * 9 + col + 1] else 0)
    return b


def _hamming(a, b):
    return bin(a ^ b).count("1")


def _read_cache(p, url=""):
    try:
        with open(p, encoding="utf-8") as f:
            d = json.loads(f.read())
        if d.get("v") != CACHE_VER or not isinstance(d, dict):
            return False, None
        # 缓存文件可以被别人写（共享目录、备份还原、恶意进程）。
        # 结构不对就当作没缓存重算 —— 宁可多下一次，也不能让图标证据被投毒。
        if d.get("u") and d["u"] != url:
            # 文件名是 url 的哈希，但别处复制来的缓存条目会带着别人的 url。
            # 这种"张冠李戴"比随机损坏更危险：它会让两个不相干图标看起来一样。
            return False, None
        h = d.get("h")
        if h is not None and not (isinstance(h, int) and 0 <= h < (1 << 64)):
            return False, None
        if d.get("why") not in ("static", "stable-anim", "unstable-anim", "error",
                                "retry", "many-frames", "bad-image"):
            return False, None
        why = d.get("why")
        if why in ("error", "retry") and time.time() - os.path.getmtime(p) > (
                RETRY_TTL if why == "retry" else ERROR_TTL):
            return False, None
        return True, d
    except Exception:
        return False, None


def _transient(e):
    import urllib.error
    if isinstance(e, urllib.error.HTTPError):
        return e.code in (408, 425, 429, 500, 502, 503, 504)
    if isinstance(e, urllib.error.URLError):
        return True
    return type(e).__name__ in ("IncompleteRead", "timeout", "TimeoutError",
                                "ConnectionResetError", "RemoteDisconnected")


def _write_cache(p, h, why, url=""):
    try:
        os.makedirs(ICON_DIR, exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            json.dump({"v": CACHE_VER, "h": h, "why": why, "u": url}, f)
    except Exception:
        pass


def hash_bytes(raw):
    """从原始字节算哈希，返回 (哈希或 None, why)。不联网，方便测试。

    解码前先过 guard：体积 / 像素 / 帧数任何一项超限都直接判不可用。
    压缩炸弹（几十 KB 的 PNG 解出 1.6GB）和 3000 帧的动图都在这里被挡掉。
    """
    ok, why = G.check_image_bytes(raw)
    if not ok:
        return None, also_reason(why)
    try:
        import io
        import warnings
        from PIL import Image

        with warnings.catch_warnings():
            warnings.simplefilter("ignore")     # 调色板+透明这类警告每张图都会刷一遍
            img = Image.open(io.BytesIO(raw))
            n = getattr(img, "n_frames", 1)
            if n <= 1:
                return _bits(img), "static"
            idx = sorted({0, n // 2, n - 1})[:MAX_FRAMES]
            hs = []
            for i in idx:
                img.seek(i)
                hs.append(_bits(img))
            intra = min(1.0 - _hamming(hs[0], h) / 64.0 for h in hs[1:]) if len(hs) > 1 else 1.0
        if intra >= STABLE_INTRA:
            return hs[0], "stable-anim"
        return None, "unstable-anim"
    except Exception:
        return None, "error"


def dhash_info(url):
    """返回 (哈希或 None, 判定原因)。

    why: static / stable-anim / unstable-anim / error / cached:*
    """
    if not url:
        return None, "empty"
    p = _path(url)
    ok, d = _read_cache(p, url)
    if ok:
        return d.get("h"), "cached:" + str(d.get("why"))

    try:
        raw = fetch_bytes(url)
    except Exception as e:
        # 区分"这个地址就是坏的"和"这次网络抖了"：后者只封锁 10 分钟，
        # 否则一次 429 会让这个图标三天内都显示成"未知"。
        why = "retry" if _transient(e) else "error"
        _write_cache(p, None, why, url)
        return None, why
    h, why = hash_bytes(raw)
    _write_cache(p, h, why, url)
    return h, why


def dhash(url):
    """返回 64 位整数；不可用（下载失败 / 动图不稳定）返回 None。"""
    return dhash_info(url)[0]


def dhash_many(urls, cache=None, workers=None):
    """并发预取一批图标哈希，填进 cache（url -> hash）。

    冷启动时耗时几乎全在下载：串行拿 2000 张要几分钟，8 路并发是十几秒。
    这里只用线程池做 IO，不做 CPU 密集的事；PIL 解码在 CPython 里会放 GIL 一部分，
    实测仍是净收益。任何一个失败都只影响它自己那一格（None = 未知）。
    """
    from concurrent.futures import ThreadPoolExecutor

    cache = cache if cache is not None else {}
    todo = [u for u in dict.fromkeys(urls) if u and u not in cache]
    if not todo:
        return cache
    workers = max(1, min(workers or ICON_WORKERS, len(todo)))
    with ThreadPoolExecutor(max_workers=workers) as ex:
        for u, h in zip(todo, ex.map(dhash, todo)):
            cache[u] = h
    return cache


def sim(h1, h2):
    """汉明距离转相似度 0..1；任一缺失返回 None（上层按未知处理）。"""
    if h1 is None or h2 is None:
        return None
    d = bin(h1 ^ h2).count("1")
    return 1.0 - d / 64.0
