"""数据源层：可插拔的 Source 注册表。

内置四类：
- modrinth   官方 v2 API
- curseforge 官方 v1 API（需密钥）
- json       任意 HTTP JSON 接口，靠 field_map 描述字段位置 —— 自己的服务器用这个
- local      本地文件（.json / .jsonl / .csv）里的模组清单

新增平台不需要改合并逻辑：实现一个 fetch(query, limit) -> list[ModItem]，
或在 sources.json 里写一条 json 配置即可。
"""
import csv
import json
import os
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass, field, asdict

from . import guard as G
from . import normalize as N
from . import sanitize as S

UA = "modmatch/0.2 (mod-aggregation research)"
MR_API = "https://api.modrinth.com/v2"
CF_API = "https://api.curseforge.com/v1"
CF_GAME_MC = 432
CF_CLASS_MOD = 6

# 项目类型：两个平台各有自己的分类维度，这里只维护"同一件东西"的对应关系。
#   mr     Modrinth 的 project_type（None = 该平台没有这类内容）
#   cf     CurseForge 的 classId
#   path   两侧的网页路径段，只用于拼 url 和日志
PROJECT_TYPES = {
    "mod":          {"mr": "mod",          "cf": 6,    "mr_path": "mod",          "cf_path": "mc-mods",         "zh": "模组"},
    "modpack":      {"mr": "modpack",      "cf": 4471, "mr_path": "modpack",      "cf_path": "modpacks",        "zh": "整合包"},
    "resourcepack": {"mr": "resourcepack", "cf": 12,   "mr_path": "resourcepack", "cf_path": "texture-packs",   "zh": "材质包"},
    "shader":       {"mr": "shader",       "cf": 6552, "mr_path": "shader",       "cf_path": "shaders",         "zh": "光影包"},
    "world":        {"mr": None,           "cf": 17,   "mr_path": None,           "cf_path": "worlds",          "zh": "世界"},
    "datapack":     {"mr": "datapack",     "cf": 6945, "mr_path": "datapack",     "cf_path": "data-packs",      "zh": "数据包"},
    "plugin":       {"mr": "plugin",       "cf": 6945, "mr_path": "plugin",       "cf_path": "bukkit-plugins",  "zh": "插件"},
}


def type_info(ptype):
    return PROJECT_TYPES.get(ptype or "mod") or PROJECT_TYPES["mod"]
# CurseForge 的 modLoader 是数字枚举：1=Forge 3=LiteLoader 4=Fabric 5=Quilt 6=NeoForge
CF_LOADER_CODES = {"1": "forge", "3": "liteloader", "4": "fabric",
                   "5": "quilt", "6": "neoforge"}
CACHE_DIR = os.path.expanduser("~/.cache/modmatch")
ICON_DIR = os.path.join(CACHE_DIR, "icons")


class SourceError(RuntimeError):
    pass


@dataclass
class ModItem:
    source: str                 # 平台标识，任意字符串
    pid: str                    # 平台内 ID
    slug: str
    title: str
    authors: list = field(default_factory=list)
    description: str = ""
    icon_url: str = ""
    downloads: int = 0
    loaders: list = field(default_factory=list)
    mc_versions: list = field(default_factory=list)
    categories: list = field(default_factory=list)
    modid: str = ""
    ptype: str = "mod"                          # 模组 / 整合包 / 材质包 / 光影包 / 世界 / 数据包
    url: str = ""
    hashes: dict = field(default_factory=dict)   # 归一化摘要，便于跨平台硬匹配
    raw: dict = field(default_factory=dict)      # 平台返回的原文（已净化/截断）
    raw_meta: dict = field(default_factory=dict) # 原文的体积与截断信息

    def as_dict(self):
        return asdict(self)


# ---------------------------------------------------------------- HTTP

_OPENER = None

# 一次查询花了多少个请求——下载页关心的是"点一下列表要打几个接口"，
# 这个数字得能测出来，不然优化全靠感觉。
STATS = {"requests": 0, "bytes": 0, "wire": 0, "retries": 0, "errors": 0}


def reset_stats():
    for k in list(STATS):
        STATS[k] = 0


def get_stats():
    return dict(STATS)



def _opener():
    global _OPENER
    if _OPENER is None:
        _OPENER = G.safe_opener()
    return _OPENER


def _get(url, headers=None, timeout=30, retries=2, data=None):
    """取 JSON。

    三道闸：目标必须是 https 且非内网（挡 SSRF）、重定向必须落在允许的域、
    响应不得超过 MAX_JSON_BYTES（挡"返回 200MB 把你拖死"）。
    """
    ok, why = G.check_url_target(url)
    if not ok:
        raise SourceError("refused url (%s): %s" % (why, url[:120]))
    # Modrinth 的版本列表动辄几百 KB，gzip 能砍到十分之一；
    # Content-Length 与解压后体积分别设闸（后者防 gzip 炸弹）。
    hdrs = {"User-Agent": UA, "Accept": "application/json",
            "Accept-Encoding": "gzip"}
    hdrs.update(headers or {})
    last = None
    for i in range(retries + 1):
        STATS["requests"] += 1
        if i:
            STATS["retries"] += 1
        try:
            req = urllib.request.Request(url, headers=hdrs, data=data)
            with _opener().open(req, timeout=timeout) as r:
                raw = G.read_capped(r)
                STATS["wire"] += len(raw)
                enc = (r.headers.get("Content-Encoding") or "").lower()
                if "gzip" in enc:
                    raw = G.gunzip_capped(raw, G.MAX_JSON_BYTES)
                STATS["bytes"] += len(raw)
                obj = json.loads(raw.decode("utf-8"))
                if not isinstance(obj, (dict, list)):
                    raise SourceError("unexpected json type: %s" % type(obj).__name__)
                return obj
        except G.BudgetExceeded as e:
            raise SourceError("oversize response: %s" % e) from None
        except urllib.error.HTTPError as e:
            if e.code in (429, 500, 502, 503, 504) and i < retries:
                time.sleep(1.2 * (i + 1))
                last = e
                continue
            raise SourceError("HTTP %s for %s" % (e.code, url.split("?")[0])) from None
        except Exception as e:
            last = e
            if i < retries:
                time.sleep(1.0)
                continue
    raise SourceError("request failed: %s" % last)


def _cf_key():
    k = os.environ.get("MODMATCH_CF_KEY")
    if k:
        return k.strip()
    p = os.environ.get("MODMATCH_CF_KEYFILE")
    if p and os.path.exists(p):
        with open(p, "r", errors="replace") as f:
            for line in f:
                line = line.strip().strip("\"'")
                if line.startswith("$2") and len(line) > 40:
                    return line
    return None


def fetch_bytes(url, timeout=25, tries=3, max_bytes=None):
    """下载二进制。CDN 偶发断流（IncompleteRead）就重试，三次都不行才抛。

    max_bytes 默认按图片上限（8MB）。jar 要单独给 40MB —— 曾经这里写死图片上限，
    结果所有 >8MB 的 jar（Create 19MB、Create: Diesel Generators…）一律下载失败，
    还被报成"所有下载源都失败"，deep 模式直接放弃最热门的那批。
    """
    import http.client

    ok, why = G.check_url_target(url)
    if not ok:
        raise SourceError("refused url (%s): %s" % (why, url[:120]))
    last = None
    for i in range(tries):
        STATS["requests"] += 1
        if i:
            STATS["retries"] += 1
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            with _opener().open(req, timeout=timeout) as r:
                return G.read_capped(r, max_bytes=max_bytes or G.MAX_IMAGE_BYTES)
        except http.client.IncompleteRead as e:
            last = e
        except Exception as e:
            last = e
        if i < tries - 1:
            # 后台并发取图时，立刻重试等于三倍压力打 CDN，反而更容易被限流
            time.sleep(0.3 * (i + 1))
    raise last


# ---------------------------------------------------------------- 基类

class Source:
    """所有数据源的接口。只需要实现 fetch()。"""

    type = "base"
    display = "未命名来源"

    def __init__(self, sid, **cfg):
        self.id = sid
        self.cfg = cfg

    def fetch(self, query, limit=8):
        raise NotImplementedError

    def __repr__(self):
        return "<Source %s:%s>" % (self.type, self.id)


# ---------------------------------------------------------------- Modrinth

class Modrinth(Source):
    type = "modrinth"
    display = "Modrinth"

    def fetch(self, query, limit=10, ptype="mod"):
        ti = type_info(ptype)
        if not ti["mr"]:
            return []                            # Modrinth 没有这类内容（如世界存档）
        facets = json.dumps([["project_type:%s" % ti["mr"]]])
        url = "%s/search?%s" % (MR_API, urllib.parse.urlencode({
            "query": query, "limit": limit, "facets": facets, "index": "relevance"}))
        data = _get(url)
        return [self._to_item(h, self.id, ptype) for h in data.get("hits", [])]

    @staticmethod
    def _to_item(h, sid="modrinth", ptype="mod"):
        title, _ = S.clean_text(h.get("title"), S.MAX_TEXT)
        author, _ = S.clean_text(h.get("author"), 64)
        raw, raw_meta = S.clean_payload(h)
        return ModItem(
            source=sid, pid=str(h.get("project_id") or "")[:64], slug=S.clean_text(h.get("slug"), 96)[0],
            title=title,
            authors=[author] if author else [],
            description=S.clean_text(h.get("description"), S.MAX_DESC)[0],
            icon_url=S.safe_url(h.get("icon_url"))[0] or "",
            downloads=_int(h.get("downloads")),
            loaders=sorted(N.loaders_of(h.get("categories") or [])),
            mc_versions=list(h.get("versions") or []),
            categories=[c for c in (h.get("categories") or []) if c not in N.LOADER_ALIAS],
            url=S.safe_url("https://modrinth.com/%s/%s" % (
                type_info(ptype)["mr_path"] or "mod", h.get("slug") or ""))[0] or "",
            raw=raw, raw_meta=raw_meta,
        )


# ---------------------------------------------------------------- CurseForge

class CurseForge(Source):
    type = "curseforge"
    display = "CurseForge"

    def _hdr(self):
        k = _cf_key()
        if not k:
            raise SourceError("missing CurseForge key (MODMATCH_CF_KEY / MODMATCH_CF_KEYFILE)")
        return {"x-api-key": k}

    def fetch(self, query, limit=10, ptype="mod"):
        ti = type_info(ptype)
        url = "%s/mods/search?%s" % (CF_API, urllib.parse.urlencode({
            "gameId": CF_GAME_MC, "classId": ti["cf"], "searchFilter": query,
            "pageSize": min(limit, 50), "sortField": 2, "sortOrder": "desc"}))
        data = _get(url, headers=self._hdr())
        return [self._to_item(d, self.id, ptype) for d in data.get("data", [])]

    @staticmethod
    def _to_item(d, sid="curseforge", ptype="mod"):
        idx = d.get("latestFilesIndexes") or []
        mc = sorted({x.get("gameVersion") for x in idx if x.get("gameVersion")})
        codes = {str(x.get("modLoader")) for x in idx if x.get("modLoader") is not None}
        loaders = sorted({CF_LOADER_CODES[c] for c in codes if c in CF_LOADER_CODES})
        title, _ = S.clean_text(d.get("name"), S.MAX_TEXT)
        authors = [S.clean_text(a.get("name"), 64)[0]
                   for a in (d.get("authors") or []) if a.get("name")]
        raw, raw_meta = S.clean_payload(d)
        return ModItem(
            source=sid, pid=str(d.get("id") or "")[:64], slug=S.clean_text(d.get("slug"), 96)[0],
            title=title,
            authors=[a for a in authors if a],
            description=S.clean_text(d.get("summary"), S.MAX_DESC)[0],
            icon_url=S.safe_url((d.get("logo") or {}).get("thumbnailUrl")
                                or (d.get("logo") or {}).get("url"))[0] or "",
            downloads=_int(d.get("downloadCount")),
            loaders=loaders, mc_versions=mc,
            categories=[c.get("slug") for c in (d.get("categories") or []) if c.get("slug")],
            ptype=ptype,
            url=S.safe_url((d.get("links") or {}).get("websiteUrl")
                           or "https://www.curseforge.com/minecraft/%s/%s"
                           % (type_info(ptype)["cf_path"], d.get("slug") or ""))[0] or "",
            raw=raw, raw_meta=raw_meta,
        )


# ---------------------------------------------------------------- 通用 JSON（接自己的服务器）

def dig(obj, path, default=None):
    """按 "data.list" / "0.name" 这类点路径取值。"""
    if path in (None, "", "."):
        return obj
    cur = obj
    for part in str(path).split("."):
        if part == "":
            continue
        if isinstance(cur, list):
            try:
                cur = cur[int(part)]
            except (ValueError, IndexError):
                return default
        elif isinstance(cur, dict):
            if part not in cur:
                return default
            cur = cur[part]
        else:
            return default
    return cur


def _int(v, cap=2 ** 62):
    """任何字段都可能被塞成字符串 / 负数 / 天文数字。统一成 [0, cap] 的整数。"""
    try:
        f = float(v)
        if f != f or f in (float("inf"), float("-inf")):   # NaN / inf
            return 0
        n = int(f)
    except (TypeError, ValueError, OverflowError):
        return 0
    return max(0, min(n, cap))


def _as_list(v):
    if v is None:
        return []
    if isinstance(v, str):
        return [v] if v else []
    if isinstance(v, (list, tuple)):
        return [x for x in v if x]
    return [v]


def sanitize_item(it):
    """把外部字段统一净化一遍（幂等）。第三方自定义 Source 也走这里，防止漏。"""
    it.title = S.clean_text(it.title, S.MAX_TEXT)[0]
    it.slug = S.clean_text(it.slug, 96)[0]
    it.description = S.clean_text(it.description, S.MAX_DESC)[0]
    it.authors = [a for a in (S.clean_text(x, 64)[0] for x in (it.authors or [])) if a]
    it.downloads = _int(it.downloads)
    it.modid = S.clean_text(it.modid, 96)[0]
    it.url = S.safe_url(it.url)[0] or ""
    it.icon_url = S.safe_url(it.icon_url)[0] or ""
    it.loaders = [x for x in (it.loaders or []) if isinstance(x, str)][:16]
    it.mc_versions = [str(x)[:16] for x in (it.mc_versions or [])][:64]
    it.categories = [str(x)[:48] for x in (it.categories or [])][:32]
    if not isinstance(it.hashes, dict):
        it.hashes = {}
    else:
        it.hashes = {k: str(v)[:64] for k, v in list(it.hashes.items())[:8] if v}
    it.pid = str(it.pid or "")[:64]
    if not isinstance(it.raw, dict):
        it.raw = {}
    if not isinstance(it.raw_meta, dict):
        it.raw_meta = {}
    return it


def _allow_cfg_host(cfg):
    """把自己服务器域名加进 URL 白名单，否则 safe_url 会把它的地址一律判为不可信。"""
    u = (cfg or {}).get("url") or ""
    if isinstance(u, str) and "://" in u:
        host = urllib.parse.urlsplit(u).hostname
        if host:
            S.allow_host(host)


class JsonSource(Source):
    """任意 HTTP JSON 接口。

    sources.json 配置示例：
    {
      "id": "kbs", "type": "json", "display": "KBS 服务器",
      "url": "https://your-server/api/mods?q={query}&limit={limit}",
      "items_path": "data",
      "headers": {"Authorization": "Bearer ..."},
      "field_map": {"pid": "id", "slug": "slug", "title": "name",
                    "authors": "author", "icon_url": "icon"}
    }
    url 里 {query} / {limit} 会被替换；没有占位符时自动追加查询参数。
    field_map 里不写的键，默认按同名取值。
    """
    type = "json"

    def fetch(self, query, limit=10):
        url = self.cfg.get("url")
        if not url:
            raise SourceError("json source %r 缺少 url" % self.id)
        if "{query}" in url or "{limit}" in url:
            url = url.replace("{query}", urllib.parse.quote(query)).replace("{limit}", str(limit))
        else:
            sep = "&" if "?" in url else "?"
            url = "%s%s" % (url, urllib.parse.urlencode(
                {self.cfg.get("query_param", "q"): query,
                 self.cfg.get("limit_param", "limit"): limit}))
        data = _get(url, headers=self.cfg.get("headers") or {})
        rows = dig(data, self.cfg.get("items_path", ""), data)
        if not isinstance(rows, list):
            raise SourceError("json source %r: items_path 没取到数组" % self.id)
        fm = self.cfg.get("field_map") or {}
        out = []
        _allow_cfg_host(self.cfg)
        for r in rows[:limit]:
            if not isinstance(r, dict):
                continue
            g = lambda k, d=None: dig(r, fm.get(k) or k, d)
            hashes = g("hashes", {})
            raw, raw_meta = S.clean_payload(r)
            out.append(ModItem(
                source=self.id,
                pid=str(g("pid", "") or g("slug", "") or ""),
                slug=str(g("slug", "") or ""),
                title=str(g("title", "") or ""),
                authors=[str(a) for a in _as_list(g("authors"))],
                description=str(g("description", "") or ""),
                icon_url=str(g("icon_url", "") or ""),
                downloads=int(g("downloads", 0) or 0),
                loaders=sorted(N.loaders_of(_as_list(g("loaders")))),
                mc_versions=[str(x) for x in _as_list(g("mc_versions"))],
                categories=[str(x) for x in _as_list(g("categories"))],
                modid=str(g("modid", "") or ""),
                url=str(g("url", "") or ""),
                hashes=dict(hashes) if isinstance(hashes, dict) else {},
                raw=raw, raw_meta=raw_meta,
            ))
            sanitize_item(out[-1])
        return out


# ---------------------------------------------------------------- 本地清单（服务器导出）

class LocalSource(Source):
    """读取本地 .json / .jsonl / .csv 的模组清单。

    用途：把服务器导出的 modlist（文件名、modid、哈希、中文名都行）当成一个来源，
    参与和其他平台的合并。
    """
    type = "local"
    display = "本地清单"

    def _load(self):
        path = self.cfg.get("path")
        if not path or not os.path.exists(path):
            raise SourceError("local source %r 文件不存在: %s" % (self.id, path))
        if path.endswith(".jsonl"):
            return [json.loads(l) for l in open(path, encoding="utf-8") if l.strip()]
        if path.endswith(".csv"):
            with open(path, encoding="utf-8", newline="") as f:
                return list(csv.DictReader(f))
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        return data if isinstance(data, list) else dig(data, self.cfg.get("items_path", "mods"), [])

    def fetch(self, query, limit=10):
        fm = self.cfg.get("field_map") or {}
        q = N.canon_slug(query)
        out = []
        for r in self._load():
            if not isinstance(r, dict):
                continue
            g = lambda k, d=None: dig(r, fm.get(k) or k, d)
            title, slug = str(g("title", "") or ""), str(g("slug", "") or "")
            hay = N.canon_slug("%s %s %s" % (title, slug, g("modid", "") or ""))
            if q and q not in hay:
                continue
            hashes = g("hashes", {})
            raw, raw_meta = S.clean_payload(r)
            out.append(ModItem(
                source=self.id, pid=str(g("pid", "") or g("modid", "") or slug),
                slug=slug, title=title,
                authors=[str(a) for a in _as_list(g("authors"))],
                description=str(g("description", "") or ""),
                icon_url=str(g("icon_url", "") or ""),
                downloads=int(g("downloads", 0) or 0),
                loaders=sorted(N.loaders_of(_as_list(g("loaders")))),
                mc_versions=[str(x) for x in _as_list(g("mc_versions"))],
                categories=[str(x) for x in _as_list(g("categories"))],
                modid=str(g("modid", "") or ""),
                url=str(g("url", "") or ""),
                hashes=dict(hashes) if isinstance(hashes, dict) else {},
                raw=raw, raw_meta=raw_meta,
            ))
            sanitize_item(out[-1])
            if len(out) >= limit:
                break
        return out


# ---------------------------------------------------------------- 注册表

SOURCE_TYPES = {
    "modrinth": Modrinth,
    "curseforge": CurseForge,
    "json": JsonSource,
    "local": LocalSource,
}


def register(type_name, cls):
    """接第三方平台：register("kbs", MySource)。"""
    SOURCE_TYPES[type_name] = cls


def make_source(sid, cfg):
    t = cfg.get("type")
    cls = SOURCE_TYPES.get(t)
    if not cls:
        raise SourceError("未知来源类型 %r（已注册: %s）" % (t, ", ".join(sorted(SOURCE_TYPES))))
    obj = cls(sid, **cfg)
    if cfg.get("display"):
        obj.display = cfg["display"]
    return obj


def load_sources(config_path=None, only=None):
    """从 sources.json 读配置；没有配置文件时退回默认两个平台。

    格式:
    {"sources": [{"id": "modrinth", "type": "modrinth"},
                 {"id": "curseforge", "type": "curseforge"},
                 {"id": "kbs", "type": "json", "url": "...", "field_map": {...}}]}
    only="modrinth,kbs" 只启用指定 id。
    """
    if not config_path:
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        cand = os.path.join(here, "sources.json")
        config_path = cand if os.path.exists(cand) else None

    if not config_path:
        cfgs = [{"id": "modrinth", "type": "modrinth", "display": "Modrinth"},
                {"id": "curseforge", "type": "curseforge", "display": "CurseForge"}]
    else:
        with open(config_path, encoding="utf-8") as f:
            raw = json.load(f)
        cfgs = raw.get("sources") if isinstance(raw, dict) else raw
        cfgs = [c for c in (cfgs or []) if c.get("enabled", True)]

    if only:
        keep = {x.strip() for x in only.split(",") if x.strip()}
        cfgs = [c for c in cfgs if c.get("id") in keep]

    out = {}
    for c in cfgs:
        c = dict(c)
        sid = c.pop("id", c.get("type"))
        out[sid] = make_source(sid, c)
    return out
