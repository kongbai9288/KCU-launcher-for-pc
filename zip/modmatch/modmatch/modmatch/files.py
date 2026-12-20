"""只读平台接口就能拿到的"文件指纹"—— 不下载任何文件。

这是给**下载页**用的：用户在页面上看一条项目，要知道"另一个平台上的是不是同一个文件"。
下整个包既慢又没意义（用户还没决定下载），所以只用两个平台的 files 接口：

  CurseForge  /v1/mods/{id}/files      → fileName, fileLength, hashes[SHA1]
  Modrinth    /v2/project/{id}/version → files[].filename, size, hashes.sha1

三档证据，从强到弱：
  1. sha1 集合有交集      —— 就是同一个文件（两个平台各自上传了同一份）
  2. 归一文件名 + 字节数同时相同 —— 几乎必然是同一个文件
  3. 文件名相同但大小/哈希不同 —— 同一个模组的两次构建，不构成"同一件"的证据

拿不到（作者禁止、接口 403）就什么都不说，绝不猜。
"""
import hashlib
import os
import time

from . import normalize as N
from . import sources as S

CACHE_DIR = os.path.expanduser("~/.cache/modmatch/files")
CACHE_TTL = 24 * 3600
MAX_FILES = 60
MAX_NAMES = 400


_MEM = {}      # 一次进程内复用：同一项目在一次查询里只打一次接口（含失败结果）


def clear_mem():
    _MEM.clear()


def _cache_path(source, pid):
    key = hashlib.sha1(("%s|%s" % (source, pid)).encode()).hexdigest()[:16]
    return os.path.join(CACHE_DIR, "%s-%s.json" % (source, key))


def _cache_get(source, pid):
    try:
        p = _cache_path(source, pid)
        if time.time() - os.path.getmtime(p) > CACHE_TTL:
            return None
        import json
        with open(p, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return None


def _cache_put(source, pid, meta):
    if not meta.get("sha1"):
        return                       # 空结果不缓存，避免一次抖动锁死一天
    try:
        import json
        os.makedirs(CACHE_DIR, exist_ok=True)
        with open(_cache_path(source, pid), "w", encoding="utf-8") as f:
            json.dump(meta, f, ensure_ascii=False)
    except Exception:
        pass


def _norm_name(name):
    """去掉扩展名与版本号，只留"这是哪个文件"。"""
    import re
    base = str(name or "").replace("\\", "/").rsplit("/", 1)[-1].lower()
    for ext in (".jar", ".zip", ".mrpack", ".litemod"):
        if base.endswith(ext):
            base = base[: -len(ext)]
            break
    base = base.split("+")[0]                        # sodium-fabric-0.5.8+mc1.21.1
    base = re.sub(r"[-_]?v?\d+(\.\d+)+[a-z0-9\-\.]*", "", base)
    base = re.sub(r"[-_]mc$", "", base)              # 残留的 "…-mc"
    return N.canon_slug(base) or base


def fingerprints(source, pid):
    """返回 {"sha1": [...], "kn": [[归一文件名, 字节数]], "n": 文件数, "via": ...}。

    进程内先查 `_MEM`：一次查询里 8 对可能有十几个项目、还互相共享，
    同一个项目重复打接口纯属浪费（失败结果也缓存，断网时不会 8 对重试 8 次）。
    """
    pid = str(pid or "")
    if not pid:
        return {"sha1": [], "kn": [], "n": 0, "error": "no-pid"}
    key = (source, pid)
    if key in _MEM:
        return _MEM[key]
    c = _cache_get(source, pid)
    if c:
        _MEM[key] = c
        return c
    sha1, kn = [], []
    try:
        if source == "curseforge":
            d = S._get("%s/mods/%s/files?pageSize=%d" % (S.CF_API, pid, MAX_FILES),
                       headers={"x-api-key": S._cf_key()})
            for f in (d.get("data") or [])[:MAX_FILES]:
                for h in f.get("hashes") or []:
                    if str(h.get("algo")) == "1" and h.get("value"):
                        sha1.append(str(h["value"]).lower())
                if f.get("fileName") and f.get("fileLength"):
                    kn.append([_norm_name(f["fileName"]), int(f["fileLength"])])
        else:
            vs = S._get("%s/project/%s/version" % (S.MR_API, pid))
            for v in (vs or [])[:MAX_FILES]:
                for f in v.get("files") or []:
                    h = (f.get("hashes") or {}).get("sha1")
                    if h:
                        sha1.append(str(h).lower())
                    if f.get("filename") and f.get("size"):
                        kn.append([_norm_name(f["filename"]), int(f["size"])])
    except Exception as e:
        bad = {"sha1": [], "kn": [], "n": 0, "error": "%s:%s" % (type(e).__name__, str(e)[:60])}
        _MEM[key] = bad
        return bad
    meta = {"sha1": sorted(set(sha1))[:MAX_NAMES], "kn": kn[:MAX_NAMES],
            "n": len(sha1), "via": source + ":api", "at": int(time.time())}
    _cache_put(source, pid, meta)
    _MEM[key] = meta
    return meta


def compare(a_meta, b_meta):
    """('same_file'|'same_build'|'different_build'|'unknown', 说明)。"""
    if not a_meta or not b_meta:
        return "unknown", "一侧没有文件列表"
    sa, sb = set(a_meta.get("sha1") or []), set(b_meta.get("sha1") or [])
    if sa and sb:
        inter = sa & sb
        if inter:
            return "same_file", "文件 sha1 一致（%s…）" % sorted(inter)[0][:12]
    ka = {(n, s) for n, s in (a_meta.get("kn") or [])}
    kb = {(n, s) for n, s in (b_meta.get("kn") or [])}
    if ka and kb:
        if ka & kb:
            n, s = sorted(ka & kb)[0]
            return "same_build", "同名同大小（%s，%d 字节）" % (n, s)
        names_a = {n for n, _ in ka}
        names_b = {n for n, _ in kb}
        if names_a & names_b:
            return "different_build", "文件名相同但大小/哈希不同（不同构建）"
    if sa and sb:
        # 两侧看到的是各自平台"最近若干个文件"的窗口，长度还不一样
        # （CF 一页 50 个，Modrinth 给全部版本），窗口不重叠是常态，
        # 不能据此说"不是同一个文件"，那是对维护者的误导。
        return "window_mismatch", "两侧文件窗口不重叠，无可比文件（不作判断）"
    return "unknown", "没有可比的文件"
