"""文本归一化与相似度。全部纯 Python，无外部依赖。"""
import re
import unicodedata

_WS = re.compile(r"[^a-z0-9]+")

# 同形字母折叠：平台上的标题会混用这些"长得一样"的字符。
#   ᴄʟᴏᴛʜ ᴄᴏɴꜰɪɢ （小型大写）、Ѕоdium（西里尔）、Ѕodium（希腊）
# 不做折叠，同一个模组会因为一个字母的码位差别被当成两个。
_CONFUSABLE = {
    # 小型大写 / 音标扩展
    "ᴀ": "a", "ʙ": "b", "ᴄ": "c", "ᴅ": "d", "ᴇ": "e", "ꜰ": "f", "ɢ": "g",
    "ʜ": "h", "ɪ": "i", "ᴊ": "j", "ᴋ": "k", "ʟ": "l", "ᴍ": "m", "ɴ": "n",
    "ᴏ": "o", "ᴘ": "p", "Q": "q", "ʀ": "r", "ꜱ": "s", "ᴛ": "t", "ᴜ": "u",
    "ᴠ": "v", "ᴡ": "w", "x": "x", "ʏ": "y", "ᴢ": "z", "ǫ": "q",
    # 西里尔
    "а": "a", "е": "e", "о": "o", "р": "p", "с": "c", "х": "x", "у": "y",
    "ѕ": "s", "і": "i", "ј": "j", "ԁ": "d", "һ": "h", "ӏ": "l", "м": "m",
    "т": "t", "н": "h", "в": "b", "к": "k", "ԛ": "q", "ԝ": "w",
    # 希腊
    "ο": "o", "α": "a", "ρ": "p", "ν": "v", "ι": "i", "κ": "k", "υ": "u",
    "ε": "e", "τ": "t", "χ": "x", "γ": "y", "η": "n", "μ": "u",
}
_CONFUSE_TABLE = str.maketrans(dict(
    list(_CONFUSABLE.items()) +
    [(k.upper(), v) for k, v in _CONFUSABLE.items() if len(k.upper()) == 1]))

LOADER_ALIAS = {
    "fabric": "fabric", "quilt": "quilt", "forge": "forge",
    "neoforge": "neoforge", "liteloader": "liteloader", "rift": "rift",
}
# 类别噪声词：不参与"身份"判断（性能/工具类这种标签两边给法差别大）
NOISE_TAGS = {
    "optimization", "utility", "decoration", "library", "api", "management",
    "adventure", "cursed", "worldgen", "equipment", "magic", "technology",
    "storage", "transportation", "mobs", "food", "misc", "miscellaneous",
    "armor", "tools", "addons", "game-mechanics", "social", "economy",
    "minigame", "map", "server", "client", "mod", "mods",
}


def norm(s):
    if not s:
        return ""
    s = unicodedata.normalize("NFKD", s)      # 全角/数学粗体/连字在这里还原
    # 格式字符直接删掉，不是替换成空格：零宽空格、软连字符、方向控制符
    # 插在词中间时（So\u200bdi\u200bum），换成空格会把一个词劈成三个。
    s = "".join(c for c in s if unicodedata.category(c) != "Cf")
    s = s.lower()                             # 先小写：Ѕ(U+0405) -> ѕ，才好折叠
    s = s.translate(_CONFUSE_TABLE)           # 同形字母折叠
    s = "".join(c for c in s if not unicodedata.combining(c))   # zalgo/组合符
    return _WS.sub(" ", s).strip()


def canon_slug(s):
    """去分隔符的紧凑形式：Sodium Extra / sodium-extra -> sodiumextra"""
    return _WS.sub("", norm(s))


_LOADER_SUFFIX = ("fabric", "forge", "neoforge", "quilt", "legacyforge")
_CAMEL = re.compile(r"(?<=[a-z0-9])(?=[A-Z])")


def slug_words(s):
    """按连字符/下划线/点/驼峰把 slug 切词。

    create-steam-n-rails / Create: Steam 'n' Rails / CreateSteamNRails
    是同一个项目的三种写法，切词后才能比对。
    """
    return norm(_CAMEL.sub(" ", str(s or ""))).split()


def slug_core_words(slug):
    """切词后去掉尾部加载器词 —— 身份词元。"""
    ws = slug_words(slug)
    while ws and ws[-1] in _LOADER_SUFFIX:
        ws.pop()
    return tuple(ws)


def identity_key(slug):
    """身份键：去掉尾部加载器词后的紧凑 slug。

    architectury-fabric / architectury-forge 是同一项目的分装，不该被当成两个模组；
    但 architectury-api 不能去掉 api（api 是名字的一部分）。
    """
    return "".join(slug_core_words(slug))


def tokens(s):
    return set(norm(s).split())


# 编辑距离是 O(n·m)：两条 5000 字的"标题"差一个字符就要跑 2500 万次，约 4 秒。
# 平台返回的标题理论上可能被塞进整段简介，所以这里必须有硬上限。
MAX_DP = 256


def lev_ratio(a, b, max_dist=None):
    """归一化编辑距离相似度，纯 Python，长度差过大时提前退出。

    `max_dist` 给了就只算"编辑距离不超过它"的带状区域（Ukkonen 带），
    超出直接返回 0.0 —— 只用在"结果会被 max() 吸收"的地方（见 lev_ratio_max）。
    不给就是精确全量 DP。
    """
    if a == b:
        return 1.0
    la, lb = len(a), len(b)
    if not la or not lb:
        return 0.0
    if abs(la - lb) / max(la, lb) > 0.6:
        return 0.0
    if max_dist is not None and max_dist < max(la, lb):
        return _lev_banded(a, b, max_dist)
    if max(la, lb) > MAX_DP:
        # 超长文本不进 DP：比前缀。前缀像才算像，前缀不像直接判 0，
        # 防止脏数据把一次搜索拖成几秒。
        head = min(MAX_DP, la, lb)
        r = lev_ratio(a[:head], b[:head])
        return r if r >= 0.90 else 0.0
    prev = list(range(lb + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return 1.0 - prev[lb] / max(la, lb)


def _lev_banded(a, b, band):
    """只算 |i-j| <= band 的对角带。带内都超过 band 就判 0（不可能落到阈值内）。"""
    la, lb = len(a), len(b)
    lmax = max(la, lb)
    INF = band + 1
    prev = [INF] * (lb + 1)
    for j in range(0, min(lb, band) + 1):
        prev[j] = j
    for i in range(1, la + 1):
        cur = [INF] * (lb + 1)
        if i <= band:
            cur[0] = i
        lo = i - band if i > band else 1
        hi = i + band if i + band < lb else lb
        row_min = INF
        for j in range(lo, hi + 1):
            cost = 0 if a[i - 1] == b[j - 1] else 1
            v = prev[j] + 1
            if cur[j - 1] + 1 < v:
                v = cur[j - 1] + 1
            if prev[j - 1] + cost < v:
                v = prev[j - 1] + cost
            cur[j] = v
            if v < row_min:
                row_min = v
        if row_min > band:
            return 0.0
        prev = cur
    d = prev[lb]
    if d > band:
        return 0.0
    return 1.0 - d / lmax


def lev_ratio_max(a, b, floor=0.0):
    """只要结果可能超过 floor 才算编辑距离，否则直接返回 0。

    编辑距离是 O(n·m)。两条 256 字的标题就要跑 6.5 万次内层循环 ——
    而绝大多数候选对根本不可能像（共同字符都不够）。这里先用字符多重集
    算一个**上界**：相似度 ≤ 共同字符数 / 较长长度。
    上界打不过 floor 就跳过，结果与精确计算一致（因为调用方只取 max）。
    """
    if a == b:
        return 1.0
    la, lb = len(a), len(b)
    if not la or not lb:
        return 0.0
    lmax = max(la, lb)
    if abs(la - lb) / lmax > 0.6:
        return 0.0
    if floor > 0.0:
        from collections import Counter
        cb = Counter(b)
        common = 0
        for ch, n in Counter(a).items():
            m = cb.get(ch)
            if m:
                common += n if n < m else m
        if common / lmax <= floor:
            return 0.0
        band = int((1.0 - floor) * lmax)
        if 0 <= band < lmax:
            return lev_ratio(a, b, max_dist=band)
    return lev_ratio(a, b)


def ngram_cos(a, b, n=3):
    """字符 n-gram 余弦相似度，用于描述/简介这类长文本。"""
    a, b = norm(a), norm(b)
    if not a or not b:
        return 0.0
    if len(a) < n or len(b) < n:
        return lev_ratio(a, b)

    def grams(s):
        return {s[i:i + n] for i in range(len(s) - n + 1)}

    ga, gb = grams(a), grams(b)
    inter = len(ga & gb)
    if not inter:
        return 0.0
    return inter / ((len(ga) * len(gb)) ** 0.5)


def jaccard(a, b):
    a, b = set(a), set(b)
    if not a or not b:
        return 0.0
    return len(a & b) / len(a | b)


def norm_author(s):
    """作者名归一化：去空格/下划线/连接符，小写。"""
    return _WS.sub("", norm(s))


def loaders_of(tags):
    out = set()
    for t in tags or []:
        t = str(t).lower()
        if t in LOADER_ALIAS:
            out.add(LOADER_ALIAS[t])
    return out


def mc_key(v):
    """'1.20.1' -> (1, 20)；保留主次版本，丢掉补丁号带来的噪声。"""
    m = re.match(r"^(\d+)\.(\d+)", str(v).strip())
    if not m:
        return None
    return (int(m.group(1)), int(m.group(2)))


def mc_overlap(va, vb):
    a = {mc_key(x) for x in va or []} - {None}
    b = {mc_key(x) for x in vb or []} - {None}
    return jaccard(a, b)
