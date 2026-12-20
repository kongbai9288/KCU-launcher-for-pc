"""下载源聚合：一个文件可能有多个地址可取，按顺序试，记下"从哪个源拿到的"。

为什么要这一层：
- CurseForge 的文件有两种"静态地址"和一种"临时地址"，作者关掉第三方分发时静态地址是 null；
- 国内直连 forgecdn 经常抖，用户会有自己的镜像（比如自建服务器）；
- 不同镜像覆盖范围不同：BMCLAPI 覆盖 Mojang/Forge/Fabric/NeoForge/Maven，**不覆盖 CurseForge**
  （官方文档 https://bmclapidoc.bangbang93.com/ 的接口清单里没有任何 curseforge 路径，
  实测 https://bmclapi2.bangbang93.com/files/8907/966/xxx.jar 返回 404）。

所以这里不写死"用哪个源"，而是给一条可配置的链：
    MODMATCH_MIRRORS="cf-api,cf-api-post,bmclapi,custom:https://my.mirror/files/{path}/{fileName}"
默认只用官方两条（cf-api、cf-api-post），其余要显式开。

每次下载都返回 attempts（源 / 状态 / 毫秒），结果进缓存与结果文件，
这样"这个包是从镜像拿的还是官方的"永远可追溯。
"""
import json
import os
import time
import urllib.parse

from . import guard as G
from . import sanitize as S
from . import sources as SR

CACHE = os.path.expanduser("~/.cache/modmatch/mirrors.json")
PROBE_TTL = 86400

BUILTIN = {
    # 官方：文件自带的静态地址（作者允许时才有）
    "cf-api": "curseforge-file-url",
    # 官方：POST /v1/mods/{id}/download-url 换一个临时地址
    "cf-api-post": "curseforge-temp-url",
    # BMCLAPI：按官方文档只有 maven/forge/fabric/neoforge 等，CF 实测不支持，探一次就记住
    "bmclapi": "https://bmclapi2.bangbang93.com/files/{path}/{fileName}",
    # Modrinth 官方 CDN（文件自带地址）
    "mr-api": "modrinth-file-url",
}


def _load_cache():
    try:
        with open(CACHE, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return {}


def _save_cache(d):
    try:
        os.makedirs(os.path.dirname(CACHE), exist_ok=True)
        with open(CACHE, "w", encoding="utf-8") as f:
            json.dump(d, f, ensure_ascii=False)
    except Exception:
        pass


def chain():
    """当前启用的源顺序。默认只用官方两条。"""
    raw = os.environ.get("MODMATCH_MIRRORS", "").strip()
    names = [x.strip() for x in raw.split(",") if x.strip()] or \
        ["cf-api", "cf-api-post", "mr-api"]
    out = []
    for n in names:
        if n.startswith("custom:"):
            tpl = n[len("custom:"):]
            if tpl.startswith("https://"):
                out.append(("custom:" + urllib.parse.urlsplit(tpl).hostname, tpl))
            continue
        if n in BUILTIN:
            out.append((n, BUILTIN[n]))
    return out


def _path_of(file_id):
    """CurseForge 的目录规则：files/{id//1000}/{id%1000}/{文件名}。"""
    fid = int(file_id)
    return "%d/%d" % (fid // 1000, fid % 1000)


def _probe_ok(name, cache):
    """镜像的支持性缓存：一天内不重复探。"""
    if name not in ("bmclapi",):
        return True
    st = cache.get(name) or {}
    if time.time() - st.get("at", 0) < PROBE_TTL:
        return bool(st.get("ok"))
    return True          # 第一次先当可用，试过再记


def _mark(name, ok):
    cache = _load_cache()
    cache[name] = {"ok": bool(ok), "at": int(time.time())}
    _save_cache(cache)


def _candidates(src, tpl, cf_mod=None, cf_file=None, modrinth_file=None):
    """把一条配置展开成具体 URL 列表。"""
    if tpl == "curseforge-file-url":
        u = (cf_file or {}).get("downloadUrl")
        return [u] if u else []
    if tpl == "curseforge-temp-url":
        if not (cf_mod and cf_file and cf_file.get("id")):
            return []
        try:
            r = SR._get("%s/mods/%s/download-url" % (SR.CF_API, cf_mod),
                        headers={"x-api-key": SR._cf_key(),
                                 "Content-Type": "application/json"},
                        data=json.dumps({"fileId": cf_file["id"]}).encode())
            u = r.get("data")
            return [u] if isinstance(u, str) else []
        except Exception as e:
            raise RuntimeError("temp-url:%s" % str(e)[:60])
    if tpl == "modrinth-file-url":
        u = (modrinth_file or {}).get("url")
        return [u] if u else []
    if "{" in tpl:
        fid = (cf_file or {}).get("id")
        name = (cf_file or {}).get("fileName") or ""
        if not fid or not name:
            return []
        S.allow_host(urllib.parse.urlsplit(tpl).hostname or "")
        return [tpl.format(fileId=fid, fileName=urllib.parse.quote(name),
                           path=_path_of(fid), modId=cf_mod or "")]
    return []


def _health():
    return (_load_cache().get("health") or {})


def _bump(name, ok, ms):
    cache = _load_cache()
    h = cache.setdefault("health", {}).setdefault(name, {"ok": 0, "fail": 0, "ms": 0})
    if ok:
        h["ok"] += 1
        h["ms"] = int(h["ms"] * 0.7 + ms * 0.3) if h["ms"] else ms
    else:
        h["fail"] += 1
    _save_cache(cache)


def _score(name):
    """排序用：失败率高的排后面，成功的按平均耗时从快到慢。"""
    h = _health().get(name)
    if not h:
        return (0.0, 0)
    total = h["ok"] + h["fail"]
    return (h["fail"] / total if total else 0.0, h["ms"] or 0)


def _plan(kind):
    """(name, tpl) 列表，按健康度排（同一首次运行时按配置顺序）。"""
    items = []
    for name, tpl in chain():
        if kind == "curseforge" and tpl == "modrinth-file-url":
            continue
        if kind == "modrinth" and tpl != "modrinth-file-url" and "{" not in tpl:
            continue
        items.append((name, tpl))
    idx = {n: i for i, (n, _) in enumerate(items)}
    items.sort(key=lambda it: (_score(it[0]), idx[it[0]]))
    return items


def _try(name, tpl, kind, cf_mod, cf_file, modrinth_file, timeout, tries, max_bytes=None):
    """跑一个源：返回 (status, blob, ms, why)。"""
    t0 = time.time()
    try:
        urls = _candidates(kind, tpl, cf_mod, cf_file, modrinth_file)
    except RuntimeError as e:
        return str(e)[:80], None, int((time.time() - t0) * 1000), None
    if not urls:
        return "no-url", None, int((time.time() - t0) * 1000), None
    why = None
    for u in urls:
        try:
            blob = SR.fetch_bytes(u, timeout=timeout, tries=tries, max_bytes=max_bytes)
        except Exception as e:
            why = "%s:%s" % (type(e).__name__, str(e)[:80])
            continue
        return "ok", blob, int((time.time() - t0) * 1000), None
    return "error", None, int((time.time() - t0) * 1000), why


def download(kind, url_hint=None, cf_mod=None, cf_file=None, modrinth_file=None,
             timeout=40, tries=2, log=None, race=None, max_bytes=None):
    """返回 (bytes, info)。info.via 是真正成功的那个源；全部失败抛 SourceError。

    多个源可用时默认"竞速"：前两个源同时开跑，谁先拿到用谁。
    国内直连 CDN 经常要卡几秒，等第一个超时再试第二个，一次搜索就被拖垮了。
    """
    if race is None:
        # 默认不竞速：cf-api 与 cf-api-post 最终落在同一个 CDN 上，同时开两枪只是
        # 把请求量翻倍（容易吃 429）。只有配了真正独立的镜像（自建）才值得开。
        race = os.environ.get("MODMATCH_MIRROR_RACE", "0") != "0"
    attempts = []
    t_all = time.time()
    plan = _plan(kind)
    i = 0
    while i < len(plan):
        batch = plan[i:i + (2 if race else 1)]
        i += len(batch)
        renamed = []
        for name, tpl in batch:
            if not _probe_ok(name, _load_cache()):
                attempts.append({"src": name, "status": "skipped(unsupported)"})
                continue
            renamed.append((name, tpl))
        if not renamed:
            continue
        if len(renamed) == 1:
            name, tpl = renamed[0]
            st, blob, ms, why = _try(name, tpl, kind, cf_mod, cf_file, modrinth_file,
                                     timeout, tries, max_bytes)
            attempts.append({"src": name, "status": st, "ms": ms, **({"why": why} if why else {})})
            _bump(name, st == "ok", ms)
            if st == "ok":
                if log:
                    log("下载源 %s 命中（%.2fs）" % (name, ms / 1000.0))
                return blob, {"via": name, "attempts": attempts,
                              "ms": int((time.time() - t_all) * 1000)}
            continue
        # 竞速：同时开跑，取最先成功
        from concurrent.futures import ThreadPoolExecutor, as_completed
        with ThreadPoolExecutor(max_workers=len(renamed)) as ex:
            futs = {ex.submit(_try, n, t, kind, cf_mod, cf_file, modrinth_file,
                              timeout, tries, max_bytes): n for n, t in renamed}
            winner = None
            for fut in as_completed(futs):
                name = futs[fut]
                st, blob, ms, why = fut.result()
                attempts.append({"src": name, "status": st, "ms": ms,
                                 **({"why": why} if why else {})})
                _bump(name, st == "ok", ms)
                if st == "ok" and winner is None:
                    winner = (name, blob, ms)
            if winner:
                if log:
                    log("下载源 %s 竞速胜出（%.2fs）" % (winner[0], winner[2] / 1000.0))
                return winner[1], {"via": winner[0], "attempts": attempts,
                                   "ms": int((time.time() - t_all) * 1000)}
    raise SR.SourceError("所有下载源都失败：%s" % json.dumps(attempts, ensure_ascii=False)[:400])


def report():
    """给测试/文档用：当前链 + 各源支持性缓存。"""
    return {"chain": [n for n, _ in chain()], "cache": _load_cache()}
