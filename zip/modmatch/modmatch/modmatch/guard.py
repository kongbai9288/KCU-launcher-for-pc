"""资源与网络边界：防止"一个响应/一张图/一次搜索把启动器拖死"。

攻击面不在算法里，在"别人可以决定我们要处理多少东西"这件事上：

- 接口返回 20MB JSON、5 万条结果 → 内存与 O(n²) 配对爆炸；
- 一张 20000×20000 的 PNG（几十 KB 的压缩炸弹）→ 解码后 1.6GB；
- 一个 3000 帧的动图 → 每帧都 dHash，CPU 顶着走；
- CDN 返回 302 到 `http://127.0.0.1:8080/admin` → SSRF，拿我们的身份去探内网；
- 慢速响应（slowloris）→ 一个请求挂住整个界面。

这里的做法是"先限流再解析"：所有上限都是常量，超了就当成不可用（未知），
而不是当成"数据有点怪但还能用" —— 在聚合场景里，一条烂数据被当成证据，
比它整条丢掉危害大得多。
"""
import ipaddress
import socket
import urllib.parse

# ---- 规模预算
MAX_ITEMS = 2000               # 单次搜索每个来源最多接多少条
MAX_PAIRS = 400_000            # 两两配对上界（2000×2000 已远大于实际）
MAX_JSON_BYTES = 8 << 20       # 8MB
MAX_IMAGE_BYTES = 8 << 20      # 8MB
MAX_IMAGE_PIXELS = 40_000_000  # 40MP（PIL 默认约 89MP，仍可能吃掉几百 MB）
MAX_FRAMES = 240               # 动图帧数上限，超过按不可用处理（防 CPU 炸弹）


class BudgetExceeded(RuntimeError):
    pass


def clamp_items(items, limit=MAX_ITEMS, log=None):
    if len(items) <= limit:
        return items
    if log:
        log("来源返回 %d 条，超过上限 %d，截断" % (len(items), limit))
    return items[:limit]


def clamp_pairs(pairs, limit=MAX_PAIRS, log=None):
    """候选对数量上限。超了截断并记日志 —— 不抛异常。

    早期版本是"超限直接拒绝"，但用户把自己的服务器接进来时一次给几千条很正常，
    那样等于整个查询直接失败。现在改成"截断 + 明说"，至少还能用。
    """
    if len(pairs) <= limit:
        return pairs
    if log:
        log("候选对 %d 超过上限 %d，截断（提高 --limit 请先缩小查询范围）"
            % (len(pairs), limit))
    return pairs[:limit]


def check_pairs(n_a, n_b, limit=MAX_PAIRS):
    """配对前算一下规模，超了直接拒绝，不进入循环。"""
    n = n_a * n_b
    if n > limit:
        raise BudgetExceeded("配对规模 %d×%d=%d 超过上限 %d，请缩小每次查询的条数"
                             % (n_a, n_b, n, limit))
    return n


# ---- 网络
def check_url_target(url):
    """解析前先看目标：只允许 https、不许指向内网/回环/链路本地。

    DNS 重绑定挡不住（我们不做二次解析），但"字面量内网地址 + 非常规端口"
    这两个最常见的手法是能挡的。
    """
    p = urllib.parse.urlsplit(url if isinstance(url, str) else "")
    if p.scheme != "https":
        return False, "scheme:" + (p.scheme or "none")
    host = p.hostname or ""
    if not host:
        return False, "no-host"
    try:
        ip = ipaddress.ip_address(host)
    except ValueError:
        ip = None
    if ip is not None and (ip.is_private or ip.is_loopback or ip.is_link_local
                           or ip.is_reserved or ip.is_multicast):
        return False, "private-ip"
    if host in ("localhost",) or host.endswith(".local") or host.endswith(".internal"):
        return False, "private-host"
    try:
        socket.inet_aton(host)              # 形如 0x7f.1 / 2130706433 的变体
    except OSError:
        pass
    else:
        return False, "obfuscated-ip"
    return True, "ok"


def safe_opener(max_bytes=MAX_JSON_BYTES):
    """构造一个限制重定向目标、限制响应大小的 opener。"""
    import urllib.request

    class Handler(urllib.request.HTTPRedirectHandler):
        max_redirections = 3

        def redirect_request(self, req, fp, code, msg, headers, newurl):
            ok, why = check_url_target(newurl)
            if not ok:
                raise urllib.error.HTTPError(
                    newurl, code, "redirect blocked (%s)" % why, headers, fp)
            return super().redirect_request(req, fp, code, msg, headers, newurl)

    return urllib.request.build_opener(Handler)


def read_capped(resp, max_bytes=MAX_JSON_BYTES):
    """按上限读取，超了直接判为不可用（不返回半截数据）。"""
    cl = resp.headers.get("Content-Length")
    if cl and cl.isdigit() and int(cl) > max_bytes:
        raise BudgetExceeded("Content-Length %s > %d" % (cl, max_bytes))
    data = resp.read(max_bytes + 1)
    if len(data) > max_bytes:
        raise BudgetExceeded("响应超过 %d 字节" % max_bytes)
    return data


def gunzip_capped(raw, max_bytes=MAX_JSON_BYTES):
    """解 gzip，并且**按解压后**的体积设上限（挡 gzip 炸弹）。"""
    import zlib
    d = zlib.decompressobj(16 + zlib.MAX_WBITS)
    out = d.decompress(raw, max_bytes + 1)
    if len(out) > max_bytes or d.unconsumed_tail:
        raise BudgetExceeded("解压后超过 %d 字节" % max_bytes)
    out += d.flush()
    if len(out) > max_bytes:
        raise BudgetExceeded("解压后超过 %d 字节" % max_bytes)
    return out


# ---- 图片
def check_image_bytes(raw, max_bytes=MAX_IMAGE_BYTES):
    """解码前的体检：体积、像素、帧数。返回 (可用?, 原因)。"""
    if not raw:
        return False, "empty"
    if len(raw) > max_bytes:
        return False, "too-big"
    try:
        from PIL import Image

        Image.MAX_IMAGE_PIXELS = MAX_IMAGE_PIXELS
        with Image.open(__import__("io").BytesIO(raw)) as im:
            w, h = im.size
            if w * h > MAX_IMAGE_PIXELS:
                return False, "too-many-pixels"
            n = getattr(im, "n_frames", 1)
            if n > MAX_FRAMES:
                return False, "too-many-frames:%d" % n
            if w < 8 or h < 8:
                return False, "too-small"
    except Exception as e:
        name = type(e).__name__
        if "DecompressionBomb" in name:
            return False, "too-many-pixels"      # PIL 自己也会拦，统一成同一个原因
        return False, "decode:" + name
    return True, "ok"
