"""「同一件东西」的内容指纹：不只模组，还有材质包 / 光影包 / 世界 / 整合包。

模组靠 `modid` 定案，别的类型没有 modid，但各有各的"身份物"：

  材质包 / 数据包  pack.mcmeta（pack_format + description）
  光影包          jar 内 shaders/ 下的文件清单指纹
  世界            level.dat 里的 Data.LevelName
  整合包          manifest.json / modrinth.index.json 里的模组清单（按文件名集合比）

原则不变：**只给证据，不猜**。拿不到就返回空 ids，判定退回模型或"未知"。
"""
import gzip
import hashlib
import io
import json
import os
import re
import struct
import time

from . import guard as G
from . import jar as J
from . import normalize as N
from . import sources as S

CACHE_DIR = os.path.expanduser("~/.cache/modmatch/content")
CACHE_TTL = 7 * 86400
MAX_LIST_ENTRIES = 20000
MAX_CONTENT_BYTES = 512 << 20      # 材质包/世界/整合包动辄上百 MB，我们只读几 KB，不设 40MB 的门
MAX_SHADER_NAMES = 400

PACK_TYPES = {"resourcepack", "datapack"}
MODLIKE_TYPES = {"mod", "plugin"}
PACKMETA_NAMES = ("pack.mcmeta",)
MODPACK_NAMES = ("manifest.json", "modrinth.index.json")
LEVEL_NAMES = ("level.dat",)

_MODPACK_JACCARD_SAME = 0.85
_MODPACK_JACCARD_DIFF = 0.50


# ---------------------------------------------------------------- 缓存

def _cache_path(ptype, source, pid):
    key = hashlib.sha1(("%s|%s|%s" % (ptype, source, pid)).encode()).hexdigest()[:16]
    return os.path.join(CACHE_DIR, "%s-%s.json" % (ptype, key))


def _cache_get(ptype, source, pid):
    try:
        p = _cache_path(ptype, source, pid)
        if time.time() - os.path.getmtime(p) > CACHE_TTL:
            return None
        with open(p, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return None


def _cache_put(ptype, source, pid, meta):
    if not meta.get("ids") or meta.get("error"):
        return                     # 失败不缓存，否则一次抖动锁死 7 天
    try:
        os.makedirs(CACHE_DIR, exist_ok=True)
        with open(_cache_path(ptype, source, pid), "w", encoding="utf-8") as f:
            json.dump(meta, f, ensure_ascii=False)
    except Exception:
        pass


# ---------------------------------------------------------------- 各类型取指纹

def _pack_ids(text):
    """pack.mcmeta → pack_format + description。"""
    d = json.loads(text)
    pack = d.get("pack") or {}
    fmt = pack.get("pack_format")
    desc = pack.get("description")
    if isinstance(desc, dict):                 # 文本组件
        desc = desc.get("text") or desc.get("translate") or ""
    elif isinstance(desc, list):
        desc = "".join(x.get("text", "") if isinstance(x, dict) else str(x) for x in desc)
    desc = N.norm(str(desc or ""))[:160]
    # 身份只认 description：pack_format 是"给哪个版本用"，同一份材质包
    # 在两个平台常常填了不同版本号，把它算进身份会把真对拆散。
    ids = ["packtext:%s" % desc] if desc else []
    return {"ids": ids, "pack_format": fmt,
            "names": [str(desc)[:60]] if desc else []}


def _shader_ids(names):
    """光影包：shaders/ 下文件清单的指纹。同一份光影在两个平台上文件清单一致。"""
    sh = sorted(n for n in names if n.startswith("shaders/") and n.count("/") >= 1)[:MAX_SHADER_NAMES]
    if len(sh) < 3:
        return {"ids": [], "note": "shaders 目录不足 3 个文件"}
    sig = hashlib.sha1("\n".join(sh).encode()).hexdigest()[:16]
    return {"ids": ["shaderset:%s" % sig], "files": len(sh)}


# ---- level.dat（gzip + NBT）里取 LevelName

def _nbt_read(buf, pos=0):
    """最小 NBT 读取器：只把 Compound / String 展开，其余类型跳过。

    level.dat 里我们只要 `Data.LevelName`，没必要实现完整 NBT。
    """
    def rd_str(p):
        (ln,) = struct.unpack(">H", buf[p:p + 2])
        return buf[p + 2:p + 2 + ln].decode("utf-8", "replace"), p + 2 + ln

    def skip(p, tag):
        if tag == 1:
            return p + 1
        if tag == 2:
            return p + 2
        if tag == 3:
            return p + 4
        if tag == 4:
            return p + 8
        if tag == 5:
            return p + 4
        if tag == 6:
            return p + 8
        if tag == 7:
            (ln,) = struct.unpack(">i", buf[p:p + 4])
            return p + 4 + max(0, ln)
        if tag == 8:
            _, p = rd_str(p)
            return p
        if tag == 9:
            inner = buf[p]
            (ln,) = struct.unpack(">i", buf[p + 1:p + 5])
            p += 5
            for _ in range(max(0, min(ln, 100000))):
                p = skip(p, inner)
            return p
        if tag == 10:
            return skip_compound(p)
        return p

    def skip_compound(p):
        while p < len(buf) and buf[p] != 0:
            t = buf[p]
            _, p = rd_str(p + 1)
            p = skip(p, t)
        return p + 1

    def read_compound(p):
        out = {}
        while p < len(buf) and buf[p] != 0:
            t = buf[p]
            name, p = rd_str(p + 1)
            if t == 8:
                out[name], p = rd_str(p)
            elif t == 10:
                sub, p = read_compound(p)      # 递归：Data 里的 LevelName 才拿得到
                out[name] = sub
            elif t == 9:
                p = skip(p, 9)
            else:
                p = skip(p, t)
        return out, p + 1

    if not buf or buf[0] != 10:
        return {}
    _, p = rd_str(pos + 1)
    out, _ = read_compound(p)
    return out


def _world_ids(blob):
    try:
        raw = gzip.decompress(blob) if blob[:2] == b"\x1f\x8b" else blob
    except Exception:
        return {"ids": [], "error": "level.dat 解压失败"}
    try:
        data = _nbt_read(raw) or {}
    except Exception:
        return {"ids": [], "error": "level.dat 解析失败"}
    name = ((data.get("Data") or {}).get("LevelName") or "").strip()
    if not name or N.norm(name) in ("world", "新世界", "新的世界"):
        return {"ids": [], "note": "世界名是默认值，不构成身份"}
    return {"ids": ["world:%s" % N.norm(name)[:80]], "names": [name[:60]]}


_VER_IN_NAME = re.compile(r"[-_]?v?\d+(\.\d+)+[a-z0-9\-]*", re.I)


def _modpack_ids(text):
    """整合包：把清单里的模组文件名归一成集合，两侧比 Jaccard。

    CurseForge 的 manifest.json 与 Modrinth 的 modrinth.index.json 格式不同，
    但都列了"装了哪些文件"，去掉路径与版本号之后可以互相比。
    """
    d = json.loads(text)
    files = d.get("files") or []
    keys = set()
    for f in files:
        if isinstance(f, dict):
            nm = f.get("name") or f.get("path") or ""
        else:
            nm = str(f)
        if not nm:
            continue
        base = nm.replace("\\", "/").rsplit("/", 1)[-1].lower()
        if base.endswith(".jar"):
            base = base[:-4]
        base = _VER_IN_NAME.sub("", base)          # 版本号不参与身份
        base = N.canon_slug(base) if base else ""
        if len(base) >= 3:
            keys.add(base)
    return {"ids": ["packmod:%s" % k for k in sorted(keys)][:800], "mods": len(keys)}


# ---------------------------------------------------------------- 取文件

def _file_of(source, pid, ptype):
    """取一条可读的文件。非模组类型放宽体积上限（反正只读片段）。"""
    cap = J.MAX_JAR_BYTES if ptype in MODLIKE_TYPES else MAX_CONTENT_BYTES
    if source == "modrinth":
        return J._mr_file(pid, max_bytes=cap)
    return J._cf_file(pid, max_bytes=cap)


def probe(ptype, source, pid, use_cache=True):
    """返回 {"ids": [...], "kind": ..., "via": ...}；失败带 error，绝不当证据。"""
    ptype = ptype or "mod"
    pid = str(pid or "")
    if not pid:
        return {"ids": [], "error": "no-pid"}
    if use_cache:
        c = _cache_get(ptype, source, pid)
        if c:
            return c
    if ptype in MODLIKE_TYPES:
        meta = J.meta_of(source, pid, use_cache=use_cache)
        meta = dict(meta)
        meta.setdefault("ids", [])
        meta["ptype"] = ptype
        return meta
    try:
        f = _file_of(source, pid, ptype)
    except Exception as e:
        return {"ids": [], "error": "api:%s" % str(e)[:80]}
    if not f or not f.get("url"):
        return {"ids": [], "error": "no-downloadable-file"}
    meta = {"file": f, "at": int(time.time()), "ptype": ptype}
    try:
        if ptype in PACK_TYPES:
            texts, info = J.read_entries(f["url"], PACKMETA_NAMES)
            meta.update(_pack_ids(texts["pack.mcmeta"]))
            meta["via"] = "range"
            meta["bytes"] = info.get("bytes")
        elif ptype == "shader":
            names, info = J.list_entries(f["url"])
            meta.update(_shader_ids(names[:MAX_LIST_ENTRIES]))
            meta["via"] = "range"
            meta["bytes"] = info.get("bytes")
        elif ptype == "world":
            texts, info = J.read_entries(f["url"], LEVEL_NAMES, binary=True, basename=True)
            meta.update(_world_ids(texts["level.dat"]))
            meta["via"] = "range"
            meta["bytes"] = info.get("bytes")
        elif ptype == "modpack":
            texts, info = J.read_entries(f["url"], MODPACK_NAMES, basename=True)
            name = next((n for n in MODPACK_NAMES if n in texts), None) or (
                next(iter(texts)) if texts else None)
            if not name:
                return {"ids": [], "error": "no-manifest"}
            meta.update(_modpack_ids(texts[name]))
            meta["via"] = "range"
            meta["bytes"] = info.get("bytes")
        else:
            return {"ids": [], "error": "unknown-type:%s" % ptype}
    except Exception as e:
        return {"ids": [], "error": "%s:%s" % (type(e).__name__, str(e)[:80])}
    _cache_put(ptype, source, pid, meta)
    return meta


def verdict(ptype, a_meta, b_meta):
    """('same'|'different'|'unknown', 说明)。整合包按清单重叠率，不按"有交集"。"""
    ptype = ptype or "mod"
    ia, ib = set(a_meta.get("ids") or []), set(b_meta.get("ids") or [])
    if ptype == "modpack":
        if len(ia) < 3 or len(ib) < 3:
            return "unknown", "清单太短，不足以比"
        inter = len(ia & ib)
        jac = inter / float(len(ia | ib) or 1)
        if jac >= _MODPACK_JACCARD_SAME:
            return "same", "模组清单重叠 %.0f%%（%d 个）" % (jac * 100, inter)
        if jac <= _MODPACK_JACCARD_DIFF:
            return "different", "模组清单重叠仅 %.0f%%" % (jac * 100)
        return "unknown", "模组清单重叠 %.0f%%，不足以判定" % (jac * 100)
    if not ia or not ib:
        return "unknown", "一侧没有内容指纹"
    if ia & ib:
        got = sorted(ia & ib)[0]
        return "same", "内容指纹一致（%s）" % got.split(":")[0]
    return "different", "内容指纹不同"
