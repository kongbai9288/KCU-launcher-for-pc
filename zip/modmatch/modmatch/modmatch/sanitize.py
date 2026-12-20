"""把"平台发来的文本"当成敌意输入处理。

威胁模型很具体：模组名、作者名、简介、图标地址都是**别人上传的内容**。
如果某个来源被渗透（或者我们接的第三方镜像本身就不干净），它能给我们喂：

- 双向控制符（U+202E 之类）：界面上把 `Sodium Official` 显示成 `laiciffO muidos`，
  或者让一个恶意包看起来像正版名字 —— 也就是 Trojan Source 那套；
- 零宽字符：`So\\u200bdi\\u200bum` 在 UI 上和 `Sodium` 一模一样，肉眼分不出；
- HTML/JS 片段：启动器如果不转义就渲染，等于把 XSS 装进客户端；
- `javascript:` / `file://` / 内网地址：用户点"下载/打开主页"直接中招。

这里只做"判断与净化"，不做渲染。所有平台字段进 `ModItem` 之前都过一遍。
"""
import json
import re
import unicodedata

MAX_TEXT = 512          # 标题/作者
MAX_DESC = 4000         # 简介

# 双向与方向控制符：这条是显示层攻击的核心，必须记下来并剥掉
_BIDI = {0x202A, 0x202B, 0x202C, 0x202D, 0x202E, 0x2066, 0x2067, 0x2068, 0x2069,
         0x200E, 0x200F, 0x061C}
_ZERO = {0x200B, 0x200C, 0x200D, 0x2060, 0xFEFF, 0x00AD}
_TAG = re.compile(r"<\s*/?\s*[a-zA-Z][^>]{0,200}>")
_CTRL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")

# 只允许这些后缀的地址给启动器"打开/下载"
ALLOW_SCHEMES = ("https",)
ALLOW_HOSTS = (
    "modrinth.com", "cdn.modrinth.com", "api.modrinth.com",
    "curseforge.com", "www.curseforge.com", "api.curseforge.com",
    "media.forgecdn.net", "edge.forgecdn.net", "mediafilez.forgecdn.net",
)
_EXTRA_HOSTS = set()


def allow_host(host):
    """把自己服务器的域名加进白名单（sources.json 里配置的来源域名）。"""
    h = (host or "").strip().lower()
    if h:
        _EXTRA_HOSTS.add(h)


def _host_ok(host):
    return (any(host == h or host.endswith("." + h) for h in ALLOW_HOSTS)
            or any(host == h or host.endswith("." + h) for h in _EXTRA_HOSTS))


_PRIVATE_HOST = re.compile(
    r"^(localhost|127\.|10\.|192\.168\.|169\.254\.|0\.|\[?::1\]?$)"
    r"|^172\.(1[6-9]|2\d|3[01])\.")


def clean_text(s, max_len=MAX_TEXT):
    """净化一条展示文本，返回 (文本, 命中标记列表)。

    标记是给审计用的：`bidi` / `zero` / `tag` / `ctrl` / `truncated`。
    出现 `bidi` 或 `tag` 的条目本身就值得人看一眼。
    """
    if not isinstance(s, str):
        s = "" if s is None else str(s)
    flags = []
    out = []
    for ch in s:
        cp = ord(ch)
        if cp in _BIDI:
            flags.append("bidi")
            continue
        if cp in _ZERO:
            flags.append("zero")
            continue
        if cp < 0x20 and ch not in "\t\n\r":
            flags.append("ctrl")
            continue
        if cp == 0x7F:
            flags.append("ctrl")
            continue
        out.append(ch)
    text = "".join(out)
    text = _CTRL.sub("", text)
    if _TAG.search(text):
        flags.append("tag")
        text = _TAG.sub("", text)
    # 全角/兼容形式统一；顺带把 NFKD 拼出来的组合符去掉
    text = unicodedata.normalize("NFKC", text)
    text = "".join(c for c in text if not unicodedata.combining(c))
    text = " ".join(text.split())
    if len(text) > max_len:
        text = text[:max_len]
        flags.append("truncated")
    return text, sorted(set(flags))


MAX_RAW_BYTES = 4096     # 单条原文的预算：够维护时对照，不足以把结果文件撑爆
MAX_RAW_DEPTH = 4


def clean_payload(obj, max_bytes=MAX_RAW_BYTES, _depth=0):
    """把"平台返回的原文"洗一遍存起来。

    存原文是为了以后维护时不用再靠记忆去分"哪条是模型判的、哪条是平台给的"。
    但它同样是陌生人的输入，所以：所有字符串过 clean_text、嵌套深度与总字节都有上限、
    超了标记 truncated。原文**不参与任何判定**，只是随结果一起吐出去。
    """
    meta = {"truncated": False, "bytes": 0}
    if not isinstance(obj, (dict, list)):
        text, flags = clean_text(obj, 512)
        meta["bytes"] = len(text.encode("utf-8"))
        return {"_value": text}, dict(meta, cleaned=flags)

    def walk(o, depth):
        if depth > MAX_RAW_DEPTH:
            meta["truncated"] = True
            return "…"
        if isinstance(o, dict):
            out = {}
            for k, v in o.items():
                key = str(k)[:64]
                out[key] = walk(v, depth + 1)
            return out
        if isinstance(o, list):
            if len(o) > 20:
                meta["truncated"] = True
            return [walk(v, depth + 1) for v in o[:20]]
        if isinstance(o, str):
            t, flags = clean_text(o, 400)
            if "truncated" in flags:
                meta["truncated"] = True
            return t
        if isinstance(o, bool) or o is None:
            return o
        if isinstance(o, (int, float)):
            if o != o or o in (float("inf"), float("-inf")):
                return None
            return o
        return str(o)[:64]

    raw = walk(obj, 0)
    size = len(json.dumps(raw, ensure_ascii=False).encode("utf-8"))
    while size > max_bytes and raw:
        # 超预算就逐步丢最大的那些键（通常是长简介、图片列表），保留身份字段
        biggest = max(raw, key=lambda k: len(str(raw[k])))
        raw.pop(biggest, None)
        meta["truncated"] = True
        size = len(json.dumps(raw, ensure_ascii=False).encode("utf-8")) if raw else 0
        if len(raw) <= 4:
            break
    meta["bytes"] = size
    return raw, meta


def safe_url(u):
    """只放行 https + 已知平台域名。返回 (地址或 None, 原因)。

    启动器会把这些地址直接交给系统浏览器/下载器，所以这里是最后一道闸：
    `javascript:`、`data:`、`file://`、内网 IP、非 443 端口一律不给。
    """
    if not isinstance(u, str):
        return None, "not-str"
    u = u.strip()
    if not u:
        return None, "empty"
    if len(u) > 2048:
        return None, "too-long"
    if any(c in u for c in "\r\n\t ") or any(ord(c) < 0x20 for c in u):
        return None, "control"          # 换行/空格注入 header 或命令行
    low = u.lower()
    if low.startswith("//"):
        return None, "scheme-relative"
    if ":" not in low.split("/")[0]:
        return None, "no-scheme"
    scheme = low.split(":", 1)[0]
    if scheme not in ALLOW_SCHEMES:
        return None, "scheme:" + scheme
    rest = low.split(":", 1)[1]
    if not rest.startswith("//"):
        return None, "no-host"
    host = rest[2:].split("/", 1)[0]
    if "@" in host:
        return None, "userinfo"          # https://evil.com@modrinth.com/ 这类障眼法
    host = host.split(":", 1)[0]
    if not host:
        return None, "no-host"
    if _PRIVATE_HOST.match(host) or host.endswith(".local") or host.endswith(".internal"):
        return None, "private-host"
    if not _host_ok(host):
        return None, "untrusted-host"
    if ":" in rest[2:].split("/", 1)[0]:
        port = rest[2:].split("/", 1)[0].split(":", 1)[1]
        if port not in ("443", ""):
            return None, "port:" + port
    return u, "ok"
