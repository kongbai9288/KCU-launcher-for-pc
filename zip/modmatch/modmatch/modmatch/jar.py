"""下 jar 看里面到底是谁（modid / mods.toml）。

这是"抽检"用的确定性证据：同一个模组在两个平台发的包，`fabric.mod.json` /
`mods.toml` 里的 modid 一定一样；两个同名但不同的模组，modid 一定不一样。

代价是一次几十 MB 的下载 + 解压，所以：只在需要定案的对上调用（同名对、
疑似档），且严格限额——jar 大小、zip 条目数、单条目解压尺寸都有上限。
"""
import hashlib
import io
import json
import os
import re
import time
import zipfile

from . import guard as G
from . import sources as S

MAX_JAR_BYTES = 40 << 20      # 单个 jar 上限 40MB
MAX_ENTRIES = 6000            # zip 条目上限
MAX_ENTRY_BYTES = 2 << 20     # 单个元数据文件解压上限 2MB
CACHE_DIR = os.path.expanduser("~/.cache/modmatch/jars")
CACHE_TTL = 7 * 86400

_TOML_ID = re.compile(r'^\s*modId\s*=\s*["\']([^"\']+)["\']', re.M)
_TOML_NAMES = ("META-INF/mods.toml", "META-INF/neoforge.mods.toml")


def _cache_path(source, pid):
    key = hashlib.sha1(("%s:%s" % (source, pid)).encode()).hexdigest()[:16]
    return os.path.join(CACHE_DIR, "%s-%s.json" % (source, key))


def _cache_get(source, pid):
    p = _cache_path(source, pid)
    try:
        if time.time() - os.path.getmtime(p) > CACHE_TTL:
            return None
        with open(p, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return None


def _cache_put(source, pid, meta):
    try:
        os.makedirs(CACHE_DIR, exist_ok=True)
        with open(_cache_path(source, pid), "w", encoding="utf-8") as f:
            json.dump(meta, f, ensure_ascii=False)
    except Exception:
        pass


def _mr_file(pid, max_bytes=None):
    """取 Modrinth 最新版本里体积最小的那个文件（主文件优先）。"""
    vs = S._get("%s/project/%s/version" % (S.MR_API, pid))
    if not isinstance(vs, list):
        return None
    for v in vs:
        files = v.get("files") or []
        files = [f for f in files if f.get("primary")] or files
        for f in files:
            if (f.get("size") or 0) <= (max_bytes or MAX_JAR_BYTES) and f.get("url"):
                return {"url": f["url"], "id": f.get("id"), "fileName": f.get("name"),
                        "size": f.get("size"),
                        "sha1": (f.get("hashes") or {}).get("sha1"),
                        "version": v.get("version_number")}
    return None


def _cf_file(pid, max_bytes=None):
    """取 CF 最新可下载文件。

    很多作者关掉了"第三方分发"，`downloadUrl` 直接是 null —— 这时要走
    /mods/{id}/download-url?fileId= 拿临时地址。这条也常被 403
    （作者明确禁止 API 下载），那就只能记"拿不到"，不能猜。
    """
    d = S._get("%s/mods/%s/files?pageSize=50" % (S.CF_API, pid),
               headers={"x-api-key": S._cf_key()})
    files = d.get("data") or []
    for f in files:
        if (f.get("fileLength") or 0) > (max_bytes or MAX_JAR_BYTES):
            continue
        hashes = {h.get("algo"): h.get("value") for h in (f.get("hashes") or [])}
        url = f.get("downloadUrl")
        if not url:
            # 作者关了"第三方分发"时 downloadUrl 是 null，只有这条 POST 能拿临时地址。
            # 世界/材质包这类项目大量如此，之前只在配了 MODMATCH_CF_MIRRORS 时才试，
            # 结果整类内容一条都读不到（表现为 no-downloadable-file）。
            try:
                # 注意是 POST + JSON body；用 GET 会 404（这条路文档写得不显眼）
                u = S._get("%s/mods/%s/download-url" % (S.CF_API, pid),
                           headers={"x-api-key": S._cf_key(),
                                    "Content-Type": "application/json"},
                           data=json.dumps({"fileId": f.get("id")}).encode()).get("data")
                url = u if isinstance(u, str) else None
            except Exception:
                url = None
        return {"url": url or "", "id": f.get("id"), "fileName": f.get("fileName"),
                "size": f.get("fileLength"), "downloadUrl": f.get("downloadUrl"),
                "sha1": hashes.get(1), "version": f.get("displayName")}
    return None


# ---------------------------------------------------------------- 只读片段

TAIL_BYTES = 64 << 10        # 尾部 64KB：EOCD 一定在里面；中央目录放得下就省一次请求
MAX_META_ENTRIES = 6         # 最多取几个元数据文件（Sinytra 一类会同时有 fabric/forge 两份）
RANGE_TIMEOUT = 25
_EOCD = b"PK\x05\x06"
_Z64_LOC = b"PK\x06\x07"
_CDH = b"PK\x01\x02"
_LOC = b"PK\x03\x04"
META_NAMES = ("fabric.mod.json", "quilt.mod.json", "META-INF/neoforge.mods.toml",
              "META-INF/mods.toml", "mcmod.info")


_RESOLVED = {}


def _resolve(url, timeout=15):
    """edge.forgecdn.net 对 Range 请求直接 404，但会 302 到 mediafilez —— 先问一跳再取。"""
    if url in _RESOLVED:
        return _RESOLVED[url]
    import urllib.error
    import urllib.request
    target = url
    for _ in range(2):
        req = urllib.request.Request(target, headers={"User-Agent": S.UA}, method="HEAD")
        try:
            with G.safe_opener(1 << 16).open(req, timeout=timeout) as r:
                final = r.geturl() or target       # 自动跟随 302 后拿到的是真正能服务的地址
                ok, _ = G.check_url_target(final)
                _RESOLVED[url] = final if ok else target
                return _RESOLVED[url]
        except urllib.error.HTTPError as e:
            loc = (e.headers or {}).get("Location")
            if e.code in (301, 302, 303, 307, 308) and loc:
                ok, _ = G.check_url_target(loc)
                if not ok:
                    break
                target = loc
                continue
            break
        except Exception:
            break
    _RESOLVED[url] = target
    return target


def _range_get(url, start, end=None, timeout=RANGE_TIMEOUT):
    """取 url 的 [start, end] 字节。返回 (bytes, 是否真的只取了这一段, 总长)。"""
    import gzip
    import http.client
    import urllib.request
    ok, why = G.check_url_target(url)
    if not ok:
        raise ValueError("refused url (%s)" % why)
    if start < 0:                      # 负偏移 = 尾部 N 字节，格式必须是 bytes=-N
        spec = "bytes=-%d" % (-start)
    elif end is None:
        spec = "bytes=%d-" % start
    else:
        spec = "bytes=%d-%d" % (start, end)
    hdr = {"User-Agent": S.UA, "Range": spec}
    req = urllib.request.Request(url, headers=hdr)
    with G.safe_opener(MAX_JAR_BYTES).open(req, timeout=timeout) as r:
        code = getattr(r, "status", 200) or 200
        total = int(r.headers.get("Content-Range", "/0").rsplit("/", 1)[-1] or 0)
        raw = r.read(MAX_JAR_BYTES + 1)
    if r.headers.get("Content-Encoding") == "gzip":
        raw = gzip.decompress(raw)
    return raw, (code == 206), total


def _eocd(buf):
    """从尾部缓冲里找 EOCD，返回 (cd_offset, cd_size, entries) 或 None。"""
    i = buf.rfind(_EOCD)
    if i < 0 or len(buf) < i + 22:
        return None
    entries = int.from_bytes(buf[i + 10:i + 12], "little")
    size = int.from_bytes(buf[i + 12:i + 16], "little")
    off = int.from_bytes(buf[i + 16:i + 20], "little")
    if off == 0xFFFFFFFF or size == 0xFFFFFFFF or entries == 0xFFFF:
        # ZIP64：真正的中央目录位置在 locator 指向的记录里
        j = buf.rfind(_Z64_LOC, 0, i)
        if j >= 0 and len(buf) >= j + 20:
            z64 = int.from_bytes(buf[j + 8:j + 16], "little")
            return ("zip64", z64, size, entries)
        return None
    return (off, size, entries)


def _parse_cd(buf):
    """解析中央目录，返回 [(name, method, comp_size, local_off)]。"""
    out, i = [], 0
    while True:
        i = buf.find(_CDH, i)
        if i < 0 or len(buf) < i + 46:
            return out
        method = int.from_bytes(buf[i + 10:i + 12], "little")
        csize = int.from_bytes(buf[i + 20:i + 24], "little")
        nlen = int.from_bytes(buf[i + 28:i + 30], "little")
        elen = int.from_bytes(buf[i + 30:i + 32], "little")
        clen = int.from_bytes(buf[i + 32:i + 34], "little")
        loff = int.from_bytes(buf[i + 42:i + 46], "little")
        name = buf[i + 46:i + 46 + nlen].decode("utf-8", "replace")
        out.append((name, method, csize, loff))
        i += 46 + nlen + elen + clen


def _inflate(blob, method):
    import zlib
    if method == 0:
        return blob
    if method == 8:
        return zlib.decompress(blob, -15)
    raise ValueError("unsupported method %d" % method)


def _scan_cd(url, timeout, wanted=None):
    """取到中央目录条目列表：[(name, method, csize, loff)]。

    wanted 给了名字时，中央目录分块读到"这些名字都出现"就停，能省掉大半流量。
    """
    try:
        _, r0, total = _range_get(url, 0, 0, timeout)      # 1 字节问总长
    except Exception:
        r0, total = False, 0
    if not r0 or not total:
        # 有些 CDN（edge.forgecdn.net）对 Range 回 404，但 302 的目标支持
        url2 = _resolve(url)
        if url2 == url:
            raise ValueError("no-range-support")
        url = url2
        _, r0, total = _range_get(url, 0, 0, timeout)
        if not r0 or not total:
            raise ValueError("no-range-support")
    tail_start = max(0, total - TAIL_BYTES)
    tail, ranged, _ = _range_get(url, tail_start, None, timeout)
    if not ranged:
        raise ValueError("tail-range-refused")
    # 断流/代理截断时尾部不是真正的文件尾，EOCD 自然找不到 —— 宁可回退整包，也不猜
    if len(tail) != total - tail_start:
        raise ValueError("short-tail %d/%d" % (len(tail), total - tail_start))
    eocd = _eocd(tail)
    if not eocd:
        raise ValueError("no-eocd")
    if eocd[0] == "zip64":
        raise ValueError("zip64")
    off, size, n_entries = eocd
    if off + size > total:
        raise ValueError("cd-out-of-range")
    CD_CHUNK = 128 << 10
    if off >= tail_start:                 # 中央目录整个落在尾部缓冲里
        return _parse_cd(tail[off - tail_start: off - tail_start + size]), n_entries, len(tail)
    buf, read = b"", 0
    while read < size:
        want = min(CD_CHUNK, size - read)
        part, ok, _ = _range_get(url, off + read, off + read + want - 1, timeout)
        if not ok or len(part) != want:
            raise ValueError("cd-range-refused")
        buf += part
        read += want
        if wanted:
            got = {n for n, _m, _c, _o in _parse_cd(buf)}
            if set(wanted) <= got:
                break
    return _parse_cd(buf), n_entries, len(tail) + read


def list_entries(url, timeout=RANGE_TIMEOUT):
    """只取条目清单（材质包 / 光影包要给"文件结构"做指纹时用）。"""
    entries, total, nbytes = _scan_cd(url, timeout)
    if not entries:
        raise ValueError("no-entries")
    return [n for n, _m, _c, _o in entries], {"via": "range", "entries": total, "bytes": nbytes}


def read_entries(url, names, timeout=RANGE_TIMEOUT, max_entries=MAX_META_ENTRIES,
                 binary=False, basename=False):
    """不下整个包：只取中央目录 + 指定的那几个条目。"""
    entries, n_entries, nbytes = _scan_cd(url, timeout, wanted=names)
    if not entries:
        raise ValueError("no-entries")
    idx = {n: (m, c, o) for n, m, c, o in entries}
    if basename:
        # 世界/整合包的包结构常常套一层同名目录（"Forest and Fields/level.dat"），
        # 只认根路径会一条都读不到。
        for n, m, c, o in entries:
            idx.setdefault(n.rsplit("/", 1)[-1].lower(), (m, c, o))
    texts, got = {}, []
    for name in names:
        if len(got) >= max_entries:
            break
        key = name.lower() if basename else name
        if key not in idx:
            continue
        method, csize, loff = idx[key]
        if csize > MAX_ENTRY_BYTES:
            continue
        head, ranged3, _ = _range_get(url, loff, loff + 30 + 4096 + csize, timeout)
        if not ranged3 or len(head) < 30:
            raise ValueError("entry-range-refused")
        nlen = int.from_bytes(head[26:28], "little")
        elen = int.from_bytes(head[28:30], "little")
        start = 30 + nlen + elen
        raw = _inflate(head[start:start + csize], method)
        texts[name] = raw if binary else raw.decode("utf-8", "replace")
        got.append(name)
        nbytes += csize + 30 + nlen + elen
    if not texts:
        raise ValueError("no-meta-entry")
    return texts, {"via": "range", "entries": n_entries, "read": got, "bytes": nbytes}


def read_meta_range(url, timeout=RANGE_TIMEOUT):
    """模组包：只取中央目录 + 元数据条目（mods.toml / fabric.mod.json …）。"""
    return read_entries(url, META_NAMES, timeout)


def meta_from_texts(texts):
    """把抽出来的文本塞进一个内存 zip，复用 parse_meta 的解析逻辑。"""
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_STORED) as zf:
        for name, txt in texts.items():
            zf.writestr(name, txt)
    return parse_meta(buf.getvalue())


def _read_entry(zf, name):
    info = zf.getinfo(name)
    if info.file_size > MAX_ENTRY_BYTES:
        return None
    return zf.read(name).decode("utf-8", "replace")


def parse_meta(blob):
    """从 jar 字节里抽 modid / 名字 / 作者。读不到就返回空，不当证据。"""
    ids, names, authors, loader = [], [], [], None
    try:
        zf = zipfile.ZipFile(io.BytesIO(blob))
    except Exception:
        return {"ids": [], "names": [], "authors": [], "loader": None}
    infos = zf.infolist()
    if len(infos) > MAX_ENTRIES:
        return {"ids": [], "names": [], "authors": [], "loader": None}
    names_in_zip = {i.filename for i in infos}
    try:
        for fn in ("fabric.mod.json", "quilt.mod.json"):
            if fn in names_in_zip:
                txt = _read_entry(zf, fn)
                if not txt:
                    continue
                d = json.loads(txt)
                if fn == "quilt.mod.json":
                    d = (d.get("quilt_loader") or {}).get("metadata") or {}
                if d.get("id"):
                    ids.append(str(d["id"]).lower())
                if d.get("name"):
                    names.append(str(d["name"]))
                p = d.get("authors") or []
                for a in p if isinstance(p, list) else [p]:
                    authors.append(a.get("name") if isinstance(a, dict) else str(a))
                loader = loader or ("fabric" if fn == "fabric.mod.json" else "quilt")
        for fn in _TOML_NAMES:
            if fn in names_in_zip:
                txt = _read_entry(zf, fn)
                if not txt:
                    continue
                found = [m.lower() for m in _TOML_ID.findall(txt)]
                # mods.toml 里 [[dependencies.x]] 也会写 modId，第一段才是自己的
                if found:
                    ids.append(found[0])
                m = re.search(r'^\s*displayName\s*=\s*["\']([^"\']+)["\']', txt, re.M)
                if m:
                    names.append(m.group(1))
                loader = loader or ("neoforge" if "neoforge" in fn else "forge")
        if "mcmod.info" in names_in_zip:
            txt = _read_entry(zf, "mcmod.info")
            if txt:
                try:
                    d = json.loads(txt)
                    for m in (d if isinstance(d, list) else [d]):
                        if m.get("modid"):
                            ids.append(str(m["modid"]).lower())
                        if m.get("name"):
                            names.append(str(m["name"]))
                        for a in (m.get("authorList") or []):
                            authors.append(str(a))
                except Exception:
                    pass
    except Exception:
        pass
    return {"ids": sorted(set(ids)), "names": names[:3],
            "authors": [a for a in authors if a][:5], "loader": loader}


def meta_of(source, pid, use_cache=True):
    """source ∈ {modrinth, curseforge}；pid 是项目 id。失败返回 {"error": ...}。"""
    pid = str(pid or "")
    if not pid:
        return {"error": "no-pid", "ids": []}
    if use_cache:
        c = _cache_get(source, pid)
        if c:
            return c
    try:
        f = _mr_file(pid) if source == "modrinth" else _cf_file(pid)
    except Exception as e:
        return {"error": "api:%r" % (e,), "ids": []}
    if not f:
        return {"error": "no-downloadable-file", "ids": []}
    # 先试"只读片段"：19MB 的 Create 只需要 ~1MB 尾部 + 一个条目
    if f.get("url"):
        texts, rinfo = None, {}
        for attempt in (1, 2):          # CDN 偶发断流：片段读便宜，值得再来一次
            try:
                texts, rinfo = read_meta_range(f["url"])
                break
            except Exception as e:
                rinfo = {"fallback": "%s:%s" % (type(e).__name__, str(e)[:60])}
                if attempt == 1:
                    time.sleep(0.4)
        if texts:
            meta = meta_from_texts(texts)
            meta.update({"file": f, "via": "range", "range": rinfo,
                         "sha1": f.get("sha1"), "mode": "range",
                         "at": int(time.time())})
            if not meta.get("error") and meta.get("ids"):
                _cache_put(source, pid, meta)
                return meta
    try:
        from . import mirror
        if source == "curseforge":
            blob, winfo = mirror.download("curseforge", cf_mod=pid, cf_file=f,
                                          timeout=40, tries=2, max_bytes=MAX_JAR_BYTES)
        else:
            blob, winfo = mirror.download("modrinth", modrinth_file=f,
                                          timeout=40, tries=2, max_bytes=MAX_JAR_BYTES)
    except Exception as e:
        return {"error": "download:%r" % (e,), "ids": []}
    if len(blob) > MAX_JAR_BYTES:
        return {"error": "too-big", "ids": []}
    meta = parse_meta(blob)
    meta.update({"file": f, "via": winfo.get("via"), "mode": "full",
                 "attempts": winfo.get("attempts"), "sha1": f.get("sha1"),
                 "sha1_actual": hashlib.sha1(blob).hexdigest(),
                 "bytes": len(blob), "at": int(time.time())})
    if meta["sha1"] and meta["sha1_actual"] and meta["sha1"] != meta["sha1_actual"]:
        meta["error"] = "sha1-mismatch"
    if not meta.get("error") and meta.get("ids"):
        _cache_put(source, pid, meta)   # 失败/空结果不进缓存，否则一次抖动会锁死 7 天
    return meta


def verdict(a_meta, b_meta):
    """('same'|'different'|'unknown', 说明)"""
    ia, ib = set(a_meta.get("ids") or []), set(b_meta.get("ids") or [])
    if not ia or not ib:
        return "unknown", "一侧没有 modid"
    if ia & ib:
        return "same", "modid 交集 %s" % sorted(ia & ib)
    return "different", "modid %s vs %s" % (sorted(ia), sorted(ib))
