"""特征工程。

性能关键：每个条目的归一化结果只算一次（profile），配对时只做集合/字符串运算。
最初版本每对都重新归一化标题、重建描述 3-gram，100×100 要 76 秒；
改成 profile + 零成本预筛后，同规模 2 秒以内。

注意：slug_sim 故意不作为模型特征。标签本身来自 slug 共识，再喂给模型它只会复读标签，
遇到"同物异 slug"就彻底失效。slug 只用于阻塞与确定性短路。
"""
import math
import re

from . import normalize as N
from . import icons

FEATURES = [
    "title_sim",   # 标题相似度（词集合 / 编辑距离取大）
    "author_sim",  # 作者署名重叠
    "desc_sim",    # 简介字符 3-gram 余弦
    "loader_sim",  # 支持加载器集合 Jaccard
    "mcver_sim",   # 支持 MC 版本（主次版本 Jaccard）
    "cat_sim",     # 非噪声类别 Jaccard
    "dl_sim",      # 下载量对数比值相似度
    "icon_sim",    # 图标 dHash 相似度
    "modid_sim",   # jar 内 modid 是否一致（1/0.5 未知/0）
]

UNKNOWN = 0.5   # 缺失取 0.5：表示"未知"，而不是"不相似"

# 通用名：只由这些词组成的标题没有身份信息。
# "API" ✕ "Library"、"Mod" ✕ "Mods"、"Forge" ✕ "NeoForge" 这类必须一律不许自动合并 ——
# 两个平台上同名的通用库极可能完全是两个项目。
GENERIC_TOKENS = {
    "api", "apis", "library", "lib", "libs", "core", "mod", "mods", "addon",
    "addons", "fabric", "forge", "neoforge", "quilt", "liteloader", "rift",
    "config", "configs", "utils", "util", "utilities", "tool", "tools",
    "fix", "fixes", "patch", "patches", "compat", "compatibility", "loader",
    "minecraft", "mc", "client", "server", "common", "base", "main", "the",
}

# 标题里的"平台标记"：同一模组在不同平台的常见后缀，去掉后完全不影响身份。
PLATFORM_MARKERS = {
    "fabric", "forge", "neoforge", "neo", "quilt", "liteloader", "rift",
    "legacy", "mc", "minecraft", "for", "and", "all", "versions", "version",
    "edition", "mod", "mods", "modded", "compatible",
}

# 标题里的"附加 / 改动标记"：出现这些词，说明是另一个项目，而不是同一个项目的别名。
# 这是用户最容易踩的坑：Sodium 与 Sodium Extra、Create 与 Create: Copycats+ 都是两个模组。
ADDON_MARKERS = {
    "plus", "extra", "extras", "addition", "additions", "addon", "addons",
    "attachment", "extension", "extensions", "extend", "extended", "expanded",
    "expansion", "integrations", "integration", "compat", "compatibility",
    "tweaks", "tweaked", "reloaded", "reload", "fork", "forked", "port",
    "ported", "refabricated", "refabricate", "continued", "continuation",
    "unofficial", "remastered", "reimagined", "deluxe", "ultimate", "complete",
    "lite", "minimal", "essentials", "companion", "bundle", "additive",
}

_VERSION_RE = re.compile(r"^\d+(\.\d+)*[a-z]?$")
# 版本后缀：1.8.+ / 1.20.1+ / 2.0 —— 先剔掉，再处理 "+"。
# 否则 "Ender Storage 1.8.+" 会多出一个 "plus"，被误判成"附加模组"。
_VERSION_SUFFIX_RE = re.compile(r"\b\d+(\.\d+)*\.?\s*\+?")
# "Add-on" 会被 norm() 拆成 "add" + "on"，附加标记就丢了。先在原文里合成一个词。
_ADDON_COMPOUND_RE = re.compile(r"\badd[-\s]?ons?\b", re.I)

MAX_TITLE = 512      # 标题归一化后截断，防止脏数据撑爆内存/耗时
MAX_DESC = 4000      # 简介只取前 4000 字符做 3-gram


def _grams(s, n=3):
    s = N.norm(s)
    if len(s) < n:
        return {s} if s else set()
    return {s[i:i + n] for i in range(len(s) - n + 1)}


def profile(item):
    """把一条记录压成可复用的比较视图。"""
    return {
        "slug": N.canon_slug(item.slug or item.title),
        "idkey": N.identity_key(item.slug or item.title),
        "slugw": frozenset(N.slug_core_words(item.slug or item.title)),
        "norm_title": N.norm(item.title)[:MAX_TITLE],
        # 关系判断专用词集：把 "+" 读成 "plus"。
        # "Copycats+" 与 "Copycats Plus" 必须等价，否则会把同一个模组判成附加模组。
        "raw": (item.title or "").strip()[:MAX_TITLE],
        "rtokens": frozenset(N.norm(
            _ADDON_COMPOUND_RE.sub("addon",
                _VERSION_SUFFIX_RE.sub(" ", item.title or "").replace("+", " plus "))).split()),
        "tokens": frozenset(N.tokens(item.title)),
        "desc_grams": frozenset(_grams((item.description or "")[:MAX_DESC])),
        "authors": frozenset(x for x in (N.norm_author(a) for a in (item.authors or [])) if x),
        "loaders": frozenset(N.loaders_of(item.loaders)),
        "mc": frozenset(x for x in (N.mc_key(v) for v in (item.mc_versions or [])) if x),
        "cats": frozenset(c for c in (item.categories or []) if c not in N.NOISE_TAGS),
        "dl": item.downloads or 0,
        "modid": item.modid or "",
        "icon_url": item.icon_url or "",
        "source": getattr(item, "source", ""),
        "hashes": dict(getattr(item, "hashes", None) or {}),
    }


def specific_tokens(pa):
    """标题里带身份信息的词（去掉通用词与太短的词）。"""
    return frozenset(t for t in pa["tokens"] if t not in GENERIC_TOKENS and len(t) >= 3)


def is_generic_title(pa):
    """整个标题都由通用词构成 —— 这种标题不构成同一模组的证据。"""
    return not specific_tokens(pa)


def _rel_tokens(p):
    """关系判断用的词集：去掉平台标记与版本号这类"不携带身份"的词。"""
    out = set()
    for t in p.get("rtokens") or p["tokens"]:
        if t in PLATFORM_MARKERS or _VERSION_RE.match(t) or len(t) < 2:
            continue
        out.add(t)
    return frozenset(out)


_SUB_SEP = (":", "|", "-", "–", "—")


def _subtitle_base(small, large):
    """"Create" 与 "Create: Steam 'n' Rails" —— 后者是"基座 + 分隔符 + 副标题"。

    这类副标题目录是独立的项目（子模组 / 分卷），不是同一模组的平台别名。
    反例必须排除：Iceberg / Iceberg [Neo/Forge]，方括号是平台标记，rest 以 "[" 开头不算副标题。
    """
    if not small or not large or not large.startswith(small) or len(large) <= len(small):
        return False
    rest = large[len(small):]
    if rest[0] in _SUB_SEP:
        return bool(rest.lstrip("".join(_SUB_SEP) + " ").strip())
    if rest[0] == " " and rest.strip()[:1] in _SUB_SEP:
        return bool(rest.strip().lstrip("".join(_SUB_SEP)).strip())
    return False


def _acronym(extra, words):
    """单个差异词正好是另一侧标题的首字母缩写（JEI / Just Enough Items）-> 同一项目。"""
    if len(extra) != 1:
        return False
    e = sorted(extra)[0]          # 取最小的那个：集合本身没有顺序，用顺序取会让结果随进程变
    if not (2 <= len(e) <= 5):
        return False
    return e == "".join(w[0] for w in words if w)


def relation(pa, pb):
    """标题层面的"是不是同一个项目"。返回 (类型, 证据词) 或 None。

    类型：
      same     去掉平台标记后词集一致（Sodium / Sodium (Fabric)）
      addon    一个是另一个 + 附加标记（Sodium / Sodium Extra，Create / Create: Copycats+）
      sibling  共享基座、各自的差异词互相不像（Xaero's Minimap / Xaero's World Map）
    """
    a, b = _rel_tokens(pa), _rel_tokens(pb)
    if not a or not b:
        return None
    if a == b:
        return ("same", set())
    if a < b or b < a:
        small, large = (a, b) if a < b else (b, a)
        extra = large - small
        if _acronym(extra, (pa if small is a else pb)["norm_title"].split()):
            return ("same", set())
        if extra and (extra <= ADDON_MARKERS or extra & ADDON_MARKERS):
            return ("addon", extra)
        ts, tl = ((pa["raw"], pb["raw"]) if small is a else (pb["raw"], pa["raw"]))
        if _subtitle_base(ts.lower(), tl.lower()):
            return ("addon", extra)
        return None          # 普通差异（如 Dynamic Lights / Sodium Dynamic Lights），交给模型
    shared = a & b
    if not shared:
        return None
    # 共享词必须至少有一个是"有身份"的词：只有 core / api / library 这类通用词相同，
    # 不构成兄弟关系（Particle Core 与 Sodium Core Shader Support 之间没有关系）。
    if not (shared - GENERIC_TOKENS):
        return None
    la, lb = a - b, b - a
    if not la or not lb or (la & lb):
        return None
    if all(len(x) <= 2 for x in la | lb):
        return None
    # 差异词里如果混着 "Addition(s)" 这种"加料标记"，它不代表身份：
    # Carpet Sky Additionals ✕ Carpet Takeneko Addition 的差异其实只有 sky / takeneko，
    # 拿 "additionals ✕ addition" 去比相似度（0.73）会直接把兄弟关系判没。
    la_i, lb_i = la - ADDON_MARKERS, lb - ADDON_MARKERS
    if la_i and lb_i:
        la, lb = la_i, lb_i
    ka, kb = max(sorted(la), key=len), max(sorted(lb), key=len)   # 同长取字典序，保证可复现
    if N.lev_ratio(ka, kb) >= 0.70:      # 差异词本身很像（extra / extras），不算兄弟
        return None
    return ("sibling", la | lb)


# 冒名信号词：出现在名字差异里的那些"权威""加料""搬运"词。
AUTHORITY_WORDS = {
    "official", "real", "original", "genuine", "legit", "authorized",
    "approved", "true", "actual", "authentic", "verified",
}
FAKE_WORDS = {
    "unofficial", "port", "ported", "fork", "forked", "patch", "patched",
    "fix", "fixed", "update", "updated", "reupload", "reuploaded", "mirror",
    "backup", "copy", "clone", "free", "download", "crack", "cracked",
    "better", "best", "faster", "new", "super", "ultra", "plus", "pro",
    "max", "premium", "shop", "store", "site", "apk", "mods", "hack",
    "cheat", "boost", "remaster", "remastered", "redux",
}
# 有人会把平台名塞进模组名冒充"官方渠道"（curseforge-sodium / mc-create）
FAKE_PREFIX = {"curseforge", "modrinth", "minecraft", "mc", "planetminecraft",
               "9minecraft", "minecraftjava"}
# 加载器词不算冒名信号：sodium-fabric 这种是同项目的分装，identity_key 已经处理
_LOOKALIKE_POOL = (AUTHORITY_WORDS | FAKE_WORDS | FAKE_PREFIX | PLATFORM_MARKERS) - set(N._LOADER_SUFFIX)


def impersonation(pa, pb, detail):
    """疑似冒名：名字几乎一样，但只是"名 + 权威/搬运词"，且作者对不上。

    典型：sodium ✕ sodium-official、create ✕ create-fabric-port-byxxx。
    这类绝不能合并 —— 用户在启动器里点"下载"，拿到的可能是别人的包。

    只在"词集严格包含"时判定，不做模糊匹配：真正的同项目异名（JEI ✕ Just Enough Items）
    不是包含关系，交给模型；附加模组（Sodium ✕ Sodium Extra）由 relation 闸门先挡。

    返回差异词集合（非空）表示命中，否则 None。
    """
    if detail["author_sim"] > 0.0:
        return None                      # 同作者 / 作者未知：不在此列
    if pa["idkey"] and pa["idkey"] == pb["idkey"]:
        return None                      # 完全同名不同作者，是另一档（见 same_name）
    wa, wb = set(pa["slugw"]), set(pb["slugw"])
    if not wa or not wb:
        return None
    if wa < wb:
        extra = wb - wa
    elif wb < wa:
        extra = wa - wb
    else:
        return None
    extra = {t for t in extra if not _VERSION_RE.match(t)}
    if not extra:
        return None
    if extra <= _LOOKALIKE_POOL:
        return extra
    return None


def _jacc(a, b):
    if not a or not b:
        return 0.0
    return len(a & b) / len(a | b)


def _author_sim(a, b):
    if not a or not b:
        return UNKNOWN
    if a & b:
        return 1.0
    for x in a:
        for y in b:
            if len(x) >= 4 and len(y) >= 4 and (x in y or y in x):
                return 0.7
    # 平台账号常带尾号：frenk02 / frenk012、jellysquid3 / jellysquid。
    # 尾号属于注册时撞名后的补位，不该让同一个人变成两个人。
    for x in a:
        for y in b:
            sx, sy = x.rstrip("0123456789"), y.rstrip("0123456789")
            if sx == sy and len(sx) >= 4 and x != y:
                return 0.7
    return 0.0


def _dl_sim(a, b):
    if a <= 0 or b <= 0:
        return UNKNOWN
    return math.exp(-abs(math.log(a / b)))


def _modid_sim(a, b):
    if a and b:
        return 1.0 if a == b else 0.0
    return UNKNOWN


def _desc_sim(pa, pb):
    a, b = pa["desc_grams"], pb["desc_grams"]
    if not a or not b:
        return UNKNOWN
    inter = len(a & b)
    return inter / ((len(a) * len(b)) ** 0.5) if inter else 0.0


def cheap_block(pa, pb):
    """零成本预筛：标题无共同词、slug 无共同前缀、作者不重叠 -> 直接丢弃。

    这一步把 100×100 里绝大部分配对挡在特征计算之前。
    """
    if pa["idkey"] and pa["idkey"] == pb["idkey"]:
        return 1.0
    if pa["tokens"] & pb["tokens"]:
        return 1.0
    a, b = pa["slug"], pb["slug"]
    if a and b and (a.startswith(b[:4]) or b.startswith(a[:4])):
        return 1.0
    if pa["authors"] & pb["authors"]:
        return 1.0
    return 0.0


def extract_profiles(pa, pb, icon_cache=None, with_icon=True):
    """返回 (向量, 明细, 阻塞分)。"""
    icon_cache = icon_cache if icon_cache is not None else {}

    # 标题相似度取四种口径的最大值。后两种是"slug 按连字符切词后与对方标题比"——
    # 一侧标题被装饰/截断时（"Steam 'n' Rails" 对 "Create: Steam 'n' Rails"），
    # slug 里的完整项目名能把这一对救回来。
    tok_sim = max(_jacc(pa["tokens"], pb["tokens"]),
                  _jacc(pa["slugw"], pb["tokens"]),
                  _jacc(pa["tokens"], pb["slugw"]))
    # 编辑距离只在这个上界还可能超过已得分数时才算（结果完全一致，省的是纯算力）
    title_sim = max(tok_sim, N.lev_ratio_max(pa["norm_title"], pb["norm_title"],
                                             floor=tok_sim))
    slug_sim = max(N.lev_ratio(pa["slug"], pb["slug"]),
                   N.lev_ratio(pa["idkey"], pb["idkey"]))

    if with_icon:
        for p in (pa, pb):
            u = p["icon_url"]
            if u and u not in icon_cache:
                icon_cache[u] = icons.dhash(u)
        icon_sim = icons.sim(icon_cache.get(pa["icon_url"] or ""),
                             icon_cache.get(pb["icon_url"] or ""))
    else:
        icon_sim = None

    detail = {
        "slug_sim": slug_sim,          # 仅诊断/阻塞，不参与打分
        "title_sim": title_sim,
        "author_sim": _author_sim(pa["authors"], pb["authors"]),
        "desc_sim": _desc_sim(pa, pb),
        "loader_sim": _jacc(pa["loaders"], pb["loaders"]),
        "mcver_sim": _jacc(pa["mc"], pb["mc"]),
        "cat_sim": _jacc(pa["cats"], pb["cats"]),
        "dl_sim": _dl_sim(pa["dl"], pb["dl"]),
        "icon_sim": UNKNOWN if icon_sim is None else icon_sim,
        "modid_sim": _modid_sim(pa["modid"], pb["modid"]),
    }
    detail["_icon_known"] = icon_sim is not None

    block = 0.42 * detail["slug_sim"] + 0.34 * detail["title_sim"] + 0.24 * detail["author_sim"]
    return [detail[k] for k in FEATURES], detail, block


def extract(a, b, icon_cache=None, with_icon=True):
    """兼容入口：内部先建 profile。批量场景请直接用 extract_profiles。"""
    return extract_profiles(profile(a), profile(b), icon_cache=icon_cache, with_icon=with_icon)
