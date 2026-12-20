"""配对判决缓存：内容变了的才算，没变的直接复用上一轮的结论。

为什么按"内容指纹"而不是按 (平台, id)：
  同一个 id 的标题/简介/作者/图标是会改的（改名、改简介、换图标），
  按 id 缓存会把旧结论套到新内容上，越用越脏。这里把参与打分的字段
  摊平成一份指纹，任何一项变了，键就变了，自然重算。

键 = sha1(版本 + 权重指纹 + 是否用图标 + 两个条目指纹的字典序)。
版本或权重一变（比如特征改了、重训了），整批缓存自动失效，不需要人工清。
"""
import hashlib
import json
import os
import time

CACHE_VER = "2024-12-pc1"
MAX_ENTRIES = 200000
TRIM_TO = 150000
TTL = 14 * 86400


def cache_dir():
    return os.path.expanduser("~/.cache/modmatch")


def model_fp():
    """权重文件的指纹：换了权重/改了特征，缓存自动失效。"""
    try:
        from .matcher import WEIGHTS_PATH
        with open(WEIGHTS_PATH, "rb") as f:
            return hashlib.sha1(f.read()).hexdigest()[:12]
    except Exception:
        return "nofp"


def item_sig(it):
    """条目指纹：只放会影响打分的字段。"""
    def _s(v):
        return "" if v is None else str(v)

    parts = [
        _s(it.source), _s(it.pid), _s(it.title), _s(it.slug),
        "|".join(sorted(_s(a) for a in (it.authors or []))),
        _s(it.description), _s(it.modid), _s(it.icon_url), _s(it.ptype),
        ",".join(sorted("%s=%s" % (k, v) for k, v in (it.hashes or {}).items())),
        ",".join(sorted(_s(x) for x in (it.loaders or []))),
        ",".join(sorted(_s(x) for x in (it.categories or []))),
    ]
    return hashlib.sha1("\x1f".join(parts).encode("utf-8", "replace")).hexdigest()[:24]


def dl_sim(a, b):
    """与 features._dl_sim 同口径：下载量只看比值。"""
    import math
    a, b = a or 0, b or 0
    if a <= 0 or b <= 0:
        return None
    return math.exp(-abs(math.log(float(a) / b)))


DL_TOL = 0.10          # 比值漂移超过这个才失效：两平台是同步增长的，10% 以内不重算


def pair_key(sig_a, sig_b, model_fp="", with_icon=True):
    a, b = sorted((sig_a, sig_b))
    raw = "%s|%s|%s|%s|%s" % (CACHE_VER, model_fp, int(bool(with_icon)), a, b)
    return hashlib.sha1(raw.encode()).hexdigest()[:32]


class PairCache:
    """进程内字典 + 落盘 JSON。命中就完全不调模型、不取图标。"""

    def __init__(self, path=None, enabled=True, model_fp="", with_icon=True):
        self.enabled = bool(enabled)
        self.path = path or os.path.join(cache_dir(), "pairs-v1.json")
        self.model_fp = model_fp or globals()["model_fp"]()
        self.with_icon = with_icon
        self.data = {}
        self.hits = 0
        self.misses = 0
        self._dirty = 0
        if self.enabled:
            self._load()

    # ---------------------------------------------------------------- io
    def _load(self):
        try:
            if time.time() - os.path.getmtime(self.path) > TTL:
                return
            with open(self.path, encoding="utf-8") as f:
                obj = json.load(f)
            if isinstance(obj, dict) and obj.get("ver") == CACHE_VER \
                    and obj.get("model") == self.model_fp:
                self.data = obj.get("pairs") or {}
        except Exception:
            self.data = {}

    def flush(self, force=False):
        if not self.enabled or (not self._dirty and not force):
            return 0
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            pairs = self.data
            if len(pairs) > MAX_ENTRIES:            # 超了按插入顺序丢最早的
                keep = list(pairs.items())[-TRIM_TO:]
                pairs = dict(keep)
                self.data = pairs
            tmp = self.path + ".tmp"
            with open(tmp, "w", encoding="utf-8") as f:
                json.dump({"ver": CACHE_VER, "model": self.model_fp,
                           "saved": int(time.time()), "pairs": pairs},
                          f, ensure_ascii=False)
            os.replace(tmp, self.path)
            n = self._dirty
            self._dirty = 0
            return n
        except Exception:
            return 0

    # ---------------------------------------------------------------- api
    def key(self, sig_a, sig_b):
        return pair_key(sig_a, sig_b, self.model_fp, self.with_icon)

    def get(self, sig_a, sig_b, dls=None):
        """命中返回裁决 dict；`dls` 给出时会复核下载量比值，漂太多就当没命中。"""
        if not self.enabled:
            return None
        v = self.data.get(self.key(sig_a, sig_b))
        if v is None:
            self.misses += 1
            return None
        if dls is not None and v.get("dls"):
            old = dl_sim(*v["dls"][:2])
            new = dl_sim(*dls[:2])
            if old is not None and new is not None and abs(old - new) > DL_TOL:
                self.misses += 1
                return None
        self.hits += 1
        return dict(v["res"])

    def put(self, sig_a, sig_b, res, dls=None):
        if not self.enabled:
            return
        self.data[self.key(sig_a, sig_b)] = {"res": res, "dls": list(dls or [])}
        self._dirty += 1

    def stats(self):
        tot = self.hits + self.misses
        return {"hits": self.hits, "misses": self.misses, "entries": len(self.data),
                "reuse": (self.hits / tot) if tot else 0.0}
