"""匹配与聚合：证据分级 -> 阻塞 -> 轻量逻辑回归 -> N 路并查集聚类。

证据分三级，越靠前越硬：
  1. hash      两边有相同摘要（sha1/sha512）→ 同一个文件，置信度 1.00
  2. slug      身份键相同（去加载器后缀）→ 同一个项目，置信度 1.00
  3. model     9 个特征过逻辑回归 → 0..1，处理"同物异 slug"这类残余情况
"""
import json
import math
import os

from . import features as F
from . import icons
from . import normalize as N

HERE = os.path.dirname(os.path.abspath(__file__))
WEIGHTS_PATH = os.path.join(os.path.dirname(HERE), "train", "weights.json")

# 权重文件缺失时的兜底先验（人工设定，不是训练结果）
FALLBACK = {
    "features": F.FEATURES,
    "mean": [0.55] * len(F.FEATURES),
    "std": [0.25] * len(F.FEATURES),
    "w": [1.90, 1.10, 0.75, 0.35, 0.25, 0.30, 0.20, 0.65, 2.60],
    "b": -4.15,
    "meta": {"source": "hand-prior", "version": "fallback"},
}

BLOCK_MIN = 0.30       # 低于此分不下载图标、不进模型
IDKEY_CONFLICT_CAP = 0.79   # 同名但作者/加载器对不上：不许自动合并，留给 --deep 定案
FILE_SAME_BUILD = 0.96      # 两边各自上传的构建同名同大小：基本就是同一件
TH_AUTO = 0.80         # 自动合并
TH_SUSPECT = 0.55      # 标记为"疑似同一模组"
HASH_KEYS = ("sha1", "sha512", "sha256", "md5", "murmur2")
# 通用名封顶：两边标题都只有"API/Library/Forge"这类词时，最多给到 suspect，永不自动合并。
CAP_GENERIC = TH_SUSPECT - 0.01
# 同作者 + 同名：这是比"像"更硬的证据。同一个作者在两个平台各挂一份同一个模组，
# 标题完全一致时不该由模型去"猜"，直接抬到高位。
AUTHOR_SAME_BOOST = 0.97
RENAME_SAME_AUTHOR = 0.93   # 同作者 + 简介≥0.90 + 标题≥0.60：改名痕迹
TITLE_SAME = 0.98


def generic_guard(pa, pb, sc):
    """通用名护栏。返回 (score, capped)。

    "API" ✕ "API"、"Forge" ✕ "NeoForge"、"Mod" ✕ "Mods" 在热门榜里都可能真实存在，
    但它们是不同的项目。这类标题没有任何身份信息，撑不起 0.8 以上的置信度。
    """
    if F.is_generic_title(pa) and F.is_generic_title(pb):
        return min(sc, CAP_GENERIC), True
    return sc, False


ALIAS_PATH = os.path.join(os.path.dirname(HERE), "data", "alias_map.json")
_ALIAS_CACHE = {"mtime": None, "map": {}}


def load_alias(path=None):
    """别名表：{"source:slug": 组号}。文件变了会自动重载。"""
    path = path or ALIAS_PATH
    if not os.path.exists(path):
        return {}
    mt = os.path.getmtime(path)
    if _ALIAS_CACHE["mtime"] == mt:
        return _ALIAS_CACHE["map"]
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    # 别名表是"强制合并"的开关：谁改了这个文件，谁就能让任意两个模组合并。
    if os.environ.get("MODMATCH_STRICT") == "1" and path == ALIAS_PATH:
        from . import integrity as I
        I.verify(strict=True)
    m = {}
    for gi, group in enumerate(data.get("groups") or []):
        for key in group:
            m[str(key).strip().lower()] = "g%d" % gi
    _ALIAS_CACHE["mtime"], _ALIAS_CACHE["map"] = mt, m
    return m


def alias_shortcut(a, b, alias=None):
    """别名表命中 -> 同一模组。缩写（rpl）、旧名（selene）、改名（ait-forge）都靠这一层。"""
    alias = load_alias() if alias is None else alias
    if not alias:
        return False
    ka = alias.get("%s:%s" % (a.source, (a.slug or "").lower()))
    kb = alias.get("%s:%s" % (b.source, (b.slug or "").lower()))
    return bool(ka) and ka == kb


def load_model(path=None, verify=True):
    """加载权重。

    加载即体检：维度/特征名/权重范围任何一项异常都直接拒绝（维度错会静默算错分，
    比崩掉更危险）；摘要不一致在 strict 模式下也拒绝，默认只打警告。
    """
    path = path or WEIGHTS_PATH
    if not os.path.exists(path):
        return dict(FALLBACK)
    with open(path) as f:
        model = json.load(f)
    if verify:
        from . import integrity as I
        I.check_model(model, F.FEATURES)
        if path == WEIGHTS_PATH:
            strict = os.environ.get("MODMATCH_STRICT") == "1"
            try:
                I.verify(strict=strict, checks="model")
            except I.IntegrityError:
                raise
    return model


# ---------------------------------------------------------------- 确定性证据

def hash_match(a, b):
    """两边有共同摘要 -> 返回命中的算法名，否则 None。

    这是唯一"零误判"的证据，拿得到就应该优先用。
    """
    if not a.hashes or not b.hashes:
        return None
    for k in HASH_KEYS:
        va, vb = a.hashes.get(k), b.hashes.get(k)
        if va and vb and str(va).lower() == str(vb).lower():
            return k
    return None


def slug_shortcut(a, b):
    """身份键相同 -> 同一项目。去掉尾部加载器词，architectury-fabric 与
    architectury-forge 视为同一项目，但 architectury-api 仍保留 api 这一节。"""
    ka = N.identity_key(a.slug or a.title)
    kb = N.identity_key(b.slug or b.title)
    return bool(ka) and ka == kb


def score(model, vec):
    if len(vec) != len(model["features"]):
        raise ValueError("特征维度不匹配: vec=%d, model=%d（权重文件与代码版本不一致）"
                         % (len(vec), len(model["features"])))
    m, s = model["mean"], model["std"]
    z = model.get("b", 0.0)
    for x, mu, sd, w in zip(vec, m, s, model["w"]):
        z += w * ((x - mu) / (sd or 1.0))
    return 1.0 / (1.0 + math.exp(-max(-30.0, min(30.0, z))))


def _evidence(detail, model, n=3):
    mu, sd, w = model["mean"], model["std"], model["w"]
    contrib = []
    for k, x, m_, s_, w_ in zip(model["features"], [detail[k] for k in model["features"]], mu, sd, w):
        contrib.append((abs(w_ * ((x - m_) / (s_ or 1.0))), k, round(x, 3)))
    contrib.sort(reverse=True)
    return [{"feature": k, "value": v} for _, k, v in contrib[:n]]


# ---------------------------------------------------------------- 候选对

def _judge_pair(a, pa, b, pb, model, icon_cache=None, with_icon=True, alias=None):
    """单对裁决，match_pairs / decide 共用，保证评估口径与线上完全一致。

    返回 None 表示被预筛丢到不值得算；否则返回候选字典（不含 a/b）。
    """
    h = hash_match(a, b)
    if h:
        _, detail, _ = F.extract_profiles(pa, pb, with_icon=False)
        return {"score": 1.0, "detail": detail,
                "evidence": [{"feature": "hash_" + h, "value": 1.0}], "kind": "hash"}

    if alias_shortcut(a, b, alias if alias is not None else load_alias()):
        _, detail, _ = F.extract_profiles(pa, pb, with_icon=False)
        return {"score": 1.0, "detail": detail,
                "evidence": [{"feature": "alias_map", "value": 1.0}], "kind": "slug"}

    # 冒名闸门放在最前面：名字只是"原名 + official/port/平台名"，作者却对不上 ——
    # 这是有人拿别人的名字做包，既不是同一项目，也不是附加模组，必须单独报出来。
    imp = F.impersonation(pa, pb, {"author_sim": F._author_sim(pa["authors"], pb["authors"])})
    if imp:
        _, detail, _ = F.extract_profiles(pa, pb, with_icon=False)
        return {"score": 0.0, "detail": detail,
                "evidence": [{"feature": "name_lookalike", "value": 1.0}],
                "kind": "different", "lookalike": sorted(imp)}

    # 关系闸门：附加模组 / 同系列兄弟模组不是同一个项目，不许合并，也不许标"疑似"。
    rel = F.relation(pa, pb)
    if rel and rel[0] != "same":
        _, detail, _ = F.extract_profiles(pa, pb, with_icon=False)
        # 唯一例外：改名。同作者 + 标题几乎一样 + 简介几乎一样，
        # 这时"差异词"属于改名痕迹（Create Efficient Gauge -> Visuals），交给模型。
        rename_like = (rel[0] == "sibling"
                       and detail["title_sim"] >= 0.80
                       and detail["author_sim"] >= 1.0
                       and detail["desc_sim"] >= 0.80)
        if not rename_like:
            return {"score": 0.0, "detail": detail, "evidence": [], "kind": "different",
                    "relation": rel[0], "extra": sorted(rel[1])}

    if pa["idkey"] and pa["idkey"] == pb["idkey"]:
        # 身份键相同是确定性证据，不做通用名封顶 ——
        # "Fabric API" 的每个词都是通用词，但两个平台确实是同一个项目。
        _, detail, _ = F.extract_profiles(pa, pb, with_icon=False)
        res = {"score": 1.0, "detail": detail,
               "evidence": [{"feature": "slug_identity", "value": 1.0}],
               "kind": "slug"}
        # 同 slug 但作者对不上：可能是账号改名（jellysquid3 / jellysquid 已按包含算 0.7），
        # 也可能是有人抢注了同名项目。仍然合并（identity 是硬证据），但要抬到 companion 里报备。
        if detail["author_sim"] == 0.0:
            res["same_name"] = True
            # 同名、作者对不上、描述也不像：这不是"同一项目换了个账号"，
            # 更像两个人各自做了个同名的东西（CarpetGUI / Carpet Trapdoors 实测如此）。
            # 身份键只放行"名字一致且至少有一处别的证据"，不单独当铁证。
            if detail.get("desc_sim", 0.0) < 0.50:
                # 不并、也不叫"冒名"（那指冒充别人）：只标"同名待确认"，
                # 两条各自出现、互相链接，让人自己判断是不是同一件东西的两个账号。
                return {"score": 0.0, "detail": detail,
                        "evidence": [{"feature": "same_name_pending", "value": 1.0}],
                        "kind": "different", "same_name": True}
            # 只在剥掉加载器词之后才同名（create ✕ create-fabric），加载器完全不重叠，
            # 作者也对不上，简介又不像 —— 这更像"同一模组的另一个移植项目"，
            # 不能给 1.00：合成一条会让 Forge 用户看到一个 Fabric 包。
            if (pa["slug"] != pb["slug"] and not (pa["loaders"] & pb["loaders"])
                    and detail.get("desc_sim", 0.0) < 0.80):
                res.update({"score": IDKEY_CONFLICT_CAP, "idkey_conflict": True,
                            "evidence": [{"feature": "idkey_loader_conflict", "value": 1.0}],
                            "same_name": True})
                return res
        return res

    if not F.cheap_block(pa, pb):
        return None

    # 一次算完：阻塞分和特征用的是同一批数字，之前算了两遍
    vec, detail, block = F.extract_profiles(pa, pb, icon_cache=icon_cache,
                                            with_icon=with_icon)
    if block < BLOCK_MIN:
        return None
    sc, capped = generic_guard(pa, pb, score(model, vec))
    ev = _evidence(detail, model)
    if (detail["author_sim"] >= 1.0 and detail["title_sim"] >= TITLE_SAME
            and not F.is_generic_title(pa) and not F.is_generic_title(pb)):
        # 通用名（API / Library / 空标题 / 纯 emoji）不能被这条抬分，否则会绕过通用名封顶
        sc = max(sc, AUTHOR_SAME_BOOST)
        ev = [{"feature": "author_same_title", "value": 1.0}] + [
            e for e in ev if e["feature"] != "author_sim"][:2]
    # 同一个作者、简介几乎一样、标题只是改名（Sodium Extras -> Sodium/Embeddium Extras）：
    # 这是"改名"而不是"两个模组"，不能被标题差一截卡在疑似档。
    rename_hit = False
    if (detail["author_sim"] >= 1.0 and detail.get("desc_sim", 0.0) >= 0.90
            and 0.60 <= detail["title_sim"] < TITLE_SAME
            and not F.is_generic_title(pa) and not F.is_generic_title(pb)):
        sc = max(sc, RENAME_SAME_AUTHOR)
        rename_hit = True
        ev = [{"feature": "author_same_desc", "value": 1.0}] + [
            e for e in ev if e["feature"] not in ("author_sim", "title_sim")][:2]

    # 标题几乎一模一样、作者却完全对不上、连简介都不像 ——
    # 这是"两个同名但不同的东西"，不能让相似度把分顶上去自动合并。
    # 若简介也高度一致（如 Carpet: altrisi ↔ gnembon 这种维护者账号），照旧合并并报备。
    out = {"score": sc, "detail": detail, "evidence": ev,
           "kind": "model", "generic": capped, "rename": bool(rename_hit)}
    if (detail["title_sim"] >= 0.90 and detail["author_sim"] == 0.0
            and detail.get("desc_sim", 1.0) < 0.50):
        out["score"] = min(sc, 0.60)
        out["same_name"] = True
        out["evidence"] = [{"feature": "slug_name_clash", "value": 1.0}] + [
            e for e in ev if e["feature"] not in ("title_sim", "author_sim")][:2]
    return out


def decide(a, b, model=None, with_icon=False, icon_cache=None):
    """给外部（评估脚本、启动器的"为什么没合并"）用的单对裁决。

    与 match_pairs 走同一段代码，不会出现"评估口径和线上不一致"。
    返回 (score, kind, detail)；被预筛丢弃时 score=0.0、kind="blocked"。
    """
    model = model or load_model()
    pa, pb = F.profile(a), F.profile(b)
    res = _judge_pair(a, pa, b, pb, model, icon_cache, with_icon, load_alias())
    if res is None:
        _, detail, _ = F.extract_profiles(pa, pb, with_icon=False)
        return 0.0, "blocked", detail
    detail = dict(res["detail"])
    if res.get("relation"):
        detail["relation"] = res["relation"]
    return res["score"], res["kind"], detail


def _pair_index(profiles, alias=None):
    """倒排索引：候选对 = 至少共享一个预筛信号的对。

    信号与 cheap_block 完全同源（共同词 / 身份键 / slug 前 3 字符 / 作者），
    外加哈希与别名表（这两类不要求标题有共同词，但必须进候选）。
    于是复杂度从 n² 降到"每条目 × 它所在桶的大小"，召回不丢：
    cheap_block 会放过的对，全部都能被索引生成出来。
    """
    idx = {}

    def add(kind, key, i):
        if key:
            idx.setdefault((kind, key), []).append(i)

    for i, p in enumerate(profiles):
        for t in p["tokens"]:
            add("tok", t, i)
        add("key", p["idkey"], i)
        for a in p["authors"]:
            add("auth", a, i)
        s = p["slug"]
        if s:
            # cheap_block 比的是前 4 字符；这里用前 3 字符开桶，
            # 桶更宽 -> 只会多出候选，不会漏（短 slug 直接整词开桶）。
            add("pre", s[:3], i)
        for algo, val in (p.get("hashes") or {}).items():
            add("hash", (algo, str(val).lower()), i)
        if alias:
            g = alias.get("%s:%s" % (p.get("source"), (p.get("slug") or "").lower()))
            if g:
                add("alias", g, i)
    return idx


def match_pairs(items_a, items_b, model=None, deep=False, icon_cache=None, with_icon=True,
                file_check=False, file_budget=None, file_stop_on_hit=False,
                pair_cache=None, log=None, brute=False):
    """两个集合之间的候选对，按分数降序。

    默认走倒排索引：只对"有可能相关"的对做完整比较。
    `brute=True` 保留了全量两两的老路径，专供等价性测试（test_index.py），
    确保索引化没有改变任何一个判断结果。
    """
    model = model or load_model()
    icon_cache = icon_cache if icon_cache is not None else {}
    from . import guard as G
    alias = load_alias()

    la, lb = list(items_a), list(items_b)
    if not la or not lb:
        return []
    pa_list = [(it, F.profile(it)) for it in la]
    pb_list = [(it, F.profile(it)) for it in lb]

    if with_icon:
        urls = {p["icon_url"] for _, p in pa_list + pb_list if p["icon_url"]}
        icons.dhash_many(list(urls), cache=icon_cache)

    # ---- 候选对
    if brute:
        pairs = [(i, j) for i in range(len(pa_list)) for j in range(len(pb_list))]
    else:
        ia = _pair_index([p for _, p in pa_list], alias)
        ib = _pair_index([p for _, p in pb_list], alias)
        cand_idx = set()
        for key, li in ia.items():
            lj = ib.get(key)
            if not lj:
                continue
            for i in li:
                for j in lj:
                    if i != j or la[i] is not lb[j]:
                        cand_idx.add((i, j))
        pairs = sorted(cand_idx)

    if log:
        log("候选对 %d / 全量 %d（%.2f%%）" % (len(pairs), len(la) * len(lb),
                                              100.0 * len(pairs) / max(1, len(la) * len(lb))))
    pairs = G.clamp_pairs(pairs, log=log)

    cands, gated, blocked = [], 0, 0
    seen = set()
    for i, j in pairs:
        a, pa = pa_list[i]
        b, pb = pb_list[j]
        if a is b or a.source == b.source:
            continue
        pair_key = (id(a), id(b)) if id(a) < id(b) else (id(b), id(a))
        if pair_key in seen:
            continue
        seen.add(pair_key)

        res = None
        sig_a = sig_b = None
        if getattr(pair_cache, "enabled", False):
            from . import pcache as PC
            sig_a, sig_b = PC.item_sig(a), PC.item_sig(b)
            cached = pair_cache.get(sig_a, sig_b, (a.downloads, b.downloads))
            if cached is not None:
                if cached.get("__blocked__"):
                    blocked += 1
                    continue
                res = cached
        if res is None:
            res = _judge_pair(a, pa, b, pb, model, icon_cache, with_icon, alias)
            if getattr(pair_cache, "enabled", False) and sig_a is not None:
                pair_cache.put(sig_a, sig_b,
                               dict(res) if res is not None else {"__blocked__": 1},
                               (a.downloads, b.downloads))
        if res is None:
            blocked += 1
            continue
        res["a"], res["b"] = a, b
        cands.append(res)
        if res["kind"] == "model":
            gated += 1

    if file_check:
        cands = _file_evidence(cands, log,
                               budget=MAX_FILE_CHECKS if file_budget is None else file_budget,
                               stop_on_hit=file_stop_on_hit)
    if deep:
        cands = _deep_adjudicate(cands, log)

    if log:
        log("配对 %d 次：预筛/阻塞丢弃 %d 次，进入打分 %d 对，图标 %d 张"
            % (len(seen), blocked, gated,
               sum(1 for v in icon_cache.values() if v is not None)))
    cands.sort(key=lambda c: c["score"], reverse=True)
    return cands


# ---------------------------------------------------------------- N 路聚类

class _DSU:
    def __init__(self):
        self.parent = {}
        self.sources = {}
        self.items = {}
        self.score = {}
        self.kind = {}
        self.tsim = {}
        self.rename = {}

    def add(self, item):
        k = (item.source, item.pid)
        self.parent.setdefault(k, k)
        self.sources.setdefault(k, {item.source})
        self.items.setdefault(k, [item])
        self.score.setdefault(k, 1.0)
        self.kind.setdefault(k, "")      # 空 = 还没定过：不能预设 "hash"，否则平局时它会赢
        self.tsim.setdefault(k, 1.0)
        self.rename.setdefault(k, False)

    def find(self, k):
        while self.parent[k] != k:
            self.parent[k] = self.parent[self.parent[k]]
            k = self.parent[k]
        return k

    def union(self, ka, kb, edge=1.0, kind="model", tsim=1.0, rename=False):
        ra, rb = self.find(ka), self.find(kb)
        if ra == rb:
            return True
        # 每个簇内每个来源最多一条，冲突就放弃这条边
        if self.sources[ra] & self.sources[rb]:
            return False
        if len(self.sources[ra]) < len(self.sources[rb]):
            ra, rb = rb, ra
        self.parent[rb] = ra
        self.sources[ra] |= self.sources[rb]
        self.items[ra] += self.items[rb]
        # 簇的置信度取"最弱的那条边"，避免一条强边把整簇抬得很高
        self.score[ra] = min(self.score.get(ra, 1.0), self.score.get(rb, 1.0), edge)
        # 簇的判定方式取最弱的一环：hash > slug > model
        # 默认值必须是空串：以前默认 "hash"，平局时 max() 取第一个，于是
        # "file"（平台声明的哈希）会被写成 "hash"，维护者看到的口径是错的。
        order = {"modid": 0, "hash": 0, "file": 0, "slug": 1, "model": 2}
        # max 取"最弱的一环"（model 最弱）；未定过的空串必须排在所有值之下，
        # 否则平局时它会把真正的证据吃掉。
        k = max(self.kind.get(ra, ""), self.kind.get(rb, ""), kind,
                key=lambda x: order.get(x, -1))
        self.kind[ra] = k
        self.tsim[ra] = min(self.tsim.get(ra, 1.0), self.tsim.get(rb, 1.0), tsim)
        self.rename[ra] = self.rename.get(ra, False) or self.rename.get(rb, False) or rename
        return True


def _ensure_ids(items_by_source, log=None):
    """补齐/去重 pid。

    DSU 的节点键是 (source, pid)。一旦 pid 缺失或重复，两个不同模组会落到同一个
    节点上，被"合并"成一条 —— 这是最难看的一种错：用户在启动器里看到的是
    两个不相干的模组被并在一起。这里给缺失/重复的补一个合成 id。
    """
    fixed = 0
    for src, items in items_by_source.items():
        seen = set()
        for it in items:
            key = str(it.pid or "")
            if not key or key in seen:
                it.pid = "auto:%d" % fixed
                fixed += 1
            seen.add(str(it.pid))
    if fixed and log:
        log("补齐 pid %d 条（缺失或来源内重复）" % fixed)
    return items_by_source


def _neg_pid(pid):
    """让"pid 更小"在 max() 里胜出：纯数字就取负，否则用字符串倒序键。"""
    p = str(pid or "")
    return (1, -int(p)) if p.isdigit() else (0, p)


def _dedupe_same_source(items_by_source, log=None):
    """同一个来源内身份键重复的，只留下载量最高的那条。

    一个平台不可能有两个 slug 相同的项目；出现重复只可能是分页重叠、
    接口重放，或者有人故意灌 20 条一样的记录把界面刷满。
    留着它们还会各自成簇（DSU 不允许同来源合并），等于帮攻击者刷条目。
    """
    dropped = 0
    for src, items in items_by_source.items():
        best = {}
        for it in items:
            # 注意用 canon_slug 而不是 identity_key：后者会剥掉尾部加载器词，
            # "adventures-in-time" 与 "adventures-in-time-forge" 会被当成同一个，
            # 那是两个真实存在的项目，误删就等于丢了一次正确合并。
            key = N.canon_slug(it.slug or it.title) or str(it.pid)
            cur = best.get(key)
            # 下载量相同就按 pid 取小的：否则两条重复记录留哪条要看输入顺序，
            # 同一份数据两次运行可能给出不同结果（实测过）。
            if cur is None or ((it.downloads or 0), _neg_pid(it.pid)) > ((cur.downloads or 0), _neg_pid(cur.pid)):
                if cur is not None:
                    dropped += 1
                best[key] = it
            else:
                dropped += 1
        items_by_source[src] = list(best.values())
    if dropped and log:
        log("同来源重复条目 %d 条已丢弃（保留下载量最高的一条）" % dropped)
    return items_by_source


MAX_DEEP_PAIRS = 24    # 一次搜索最多对 24 对下 jar（并发跑，仍是几秒级）
DEEP_WORKERS = 8     # 一次搜索最多下 40 对 jar（再多就是几十秒起步，界面会卡住）


MAX_FILE_CHECKS = 8      # 一次查询最多核 8 对的文件列表（每对两次 JSON，都是几 KB）


def _apply_file_verdict(c, vd, why):
    """把文件指纹的结论写回候选对，返回 'hit'/'build'/'diff'/''。"""
    if vd == "same_file":
        c.update({"score": 1.0, "kind": "file", "file": why,
                  "evidence": [{"feature": "file_sha1_same", "value": 1.0}]})
        return "hit"
    if vd == "same_build":
        c.update({"score": FILE_SAME_BUILD, "kind": "file", "file": why,
                  "evidence": [{"feature": "file_name_size_same", "value": 1.0}]})
        return "build"
    if vd == "different_build":
        # 不同构建是常态（各平台各自编译），不能据此否定，只记一笔
        c["file_mismatch"] = why
        return "diff"
    return ""


def _file_evidence(cands, log=None, budget=MAX_FILE_CHECKS, stop_on_hit=False):
    """用平台 files 接口的 sha1/大小/文件名定案 —— **不下载任何文件**。

    下载页要的就是这个：用户还没点下载，我们不能为了判断去拉几十 MB。
    两个平台的 files 接口都直接给 sha1，跨平台同一次上传的文件哈希一致，
    所以"同一个文件"这件事可以只用 JSON 证实。

    `budget` 限制最多核几对；`stop_on_hit=True` 时一命中同文件就停
    —— 下载页只关心"这个项目是不是对面那个"，没有第二条要答。
    """
    from . import files
    from concurrent.futures import ThreadPoolExecutor
    picked = []
    for c in sorted(cands, key=lambda x: -x.get("score", 0.0)):
        if c.get("kind") in ("hash", "modid", "slug", "file"):
            continue
        d = c.get("detail") or {}
        if not (c.get("score", 0) >= 0.45 or d.get("title_sim", 0) >= 0.90):
            continue
        if len(picked) >= budget:
            break
        picked.append(c)
    if not picked:
        return cands
    tally = {"hit": 0, "build": 0, "diff": 0}
    if stop_on_hit:
        # 逐对查：命中最强的证据就不用再花请求了
        for c in picked:
            fa = files.fingerprints(c["a"].source, c["a"].pid)
            fb = files.fingerprints(c["b"].source, c["b"].pid)
            vd, why = files.compare(fa, fb)
            got = _apply_file_verdict(c, vd, why)
            if got:
                tally[got] += 1
            if got == "hit":
                # 已经答了"这一条就是对面那条"，后面的对不必再花请求；
                # 但要留痕，否则维护者会以为这些对"核过文件指纹且只到模型级"。
                for rest in picked[picked.index(c) + 1:]:
                    rest["file_unchecked"] = True
                if log:
                    left = len(picked) - picked.index(c) - 1
                    if left:
                        log("文件指纹已命中，剩余 %d 对不再核对（已标记 file_unchecked）" % left)
                break
    else:
        want = set()
        for c in picked:
            for side in ("a", "b"):
                it = c[side]
                want.add((it.source, it.pid))
        with ThreadPoolExecutor(max_workers=4) as ex:
            metas = dict(zip(want, ex.map(lambda k: files.fingerprints(k[0], k[1]), want)))
        for c in picked:
            fa = metas.get((c["a"].source, c["a"].pid)) or {}
            fb = metas.get((c["b"].source, c["b"].pid)) or {}
            vd, why = files.compare(fa, fb)
            got = _apply_file_verdict(c, vd, why)
            if got:
                tally[got] += 1
    if log and any(tally.values()):
        log("文件指纹（不下载）：同文件 %d 对，同名同大小 %d 对，不同构建 %d 对"
            % (tally["hit"], tally["build"], tally["diff"]))
    return cands


def _deep_adjudicate(cands, log=None):
    """对"差一点定案"的对，下 jar 看 modid 定案（只对少数对做，结果有缓存）。

    只处理 0.45 分以上、或标题几乎一样的对；已经有确定性证据（哈希/modid/标识）的不再重复下。
    按分数从高到低取，最多 MAX_DEEP_PAIRS 对——"Create" 这种全站带同一个词的主题，
    能凑出上百对落在这个区间，不设上限就是几十秒的下载风暴。
    """
    from . import content
    from concurrent.futures import ThreadPoolExecutor
    hit = miss = unknown = skipped = 0
    ordered = sorted(cands, key=lambda c: -c.get("score", 0.0))
    picked = []
    for c in ordered:
        if c.get("kind") in ("hash", "modid", "slug") and not c.get("idkey_conflict"):
            continue
        d = c.get("detail") or {}
        # 只在"再有点证据就会改判"的区间下 jar：
        #   - 分数落在阈值附近（0.45~0.92）
        #   - 或者标题几乎一模一样（≥0.95，这类多半被别的闸门判死了，值得翻案）
        # 0.90~0.95 这一段是"名字像但十有八九是不同东西"，下 jar 纯浪费——Create 生态里占了大头。
        sc = c.get("score", 0.0)
        ts = d.get("title_sim", 0.0)
        if not (c.get("idkey_conflict") or 0.45 <= sc < 0.92 or ts >= 0.95):
            continue
        if len(picked) >= MAX_DEEP_PAIRS:
            skipped += 1
            continue
        picked.append(c)
    if not picked:
        return cands
    # 并发下 jar：40 对就是 80 个文件，串行要几分钟，界面上就是"卡死"
    # 一个项目可能出现在好几对里：先去重，别把同一个包下一次又下一次
    uniq = []
    seen = set()
    for c in picked:
        ptype = getattr(c["a"], "ptype", "mod") or "mod"
        for side in ("a", "b"):
            k = (c[side].source, c[side].pid, ptype)
            if k not in seen and c[side].pid:
                seen.add(k)
                uniq.append(k)
    with ThreadPoolExecutor(max_workers=DEEP_WORKERS) as ex:
        metas = dict(zip(uniq, ex.map(lambda j: content.probe(j[2], j[0], j[1]), uniq)))
    for c in picked:
        ptype = getattr(c["a"], "ptype", "mod") or "mod"
        ma = metas.get((c["a"].source, c["a"].pid, ptype)) or {}
        mb = metas.get((c["b"].source, c["b"].pid, ptype)) or {}
        vd, why = content.verdict(ptype, ma, mb)
        d = c.get("detail") or {}
        if vd == "same":
            c.update({"score": 1.0, "kind": "modid", "jar": why,
                      "evidence": [{"feature": "content_same", "value": 1.0}]})
            # modid 相同但作者对不上、简介也不像：可能是被人拿了同一个 modid
            # （这种包在客户端里本来就会冲突），合并但要报备让人看一眼。
            if d.get("author_sim", 1.0) == 0.0 and d.get("desc_sim", 1.0) < 0.50:
                c["same_name"] = True
            hit += 1
        elif vd == "different":
            c.update({"score": 0.0, "kind": "different", "jar": why,
                      "evidence": [{"feature": "content_diff", "value": 1.0}]})
            miss += 1
        else:
            unknown += 1
    if log and (hit or miss or unknown or skipped):
        log("内容定案：指纹一致 %d 对，指纹不同 %d 对，拿不到 %d 对%s"
            % (hit, miss, unknown,
               "，超预算未查 %d 对" % skipped if skipped else ""))
    return cands


def aggregate_multi(items_by_source, model=None, icon_cache=None, with_icon=True, log=None,
                    deep=False, file_check=False, page="search", pair_cache=None):
    """把任意多个来源的结果聚成条目。items_by_source: {source_id: [ModItem]}

    `page`：
      search   —— 搜索列表：核最多 8 对文件指纹，尽量把整页并干净；
      download —— 下载页：只答"这个项目是不是对面那个"，核 2 对本就够，
                  一命中就停，且强制不开 deep（那里没人等 20 秒，也没必要下文件）。
    """
    if pair_cache is False:
        pair_cache = None
    if pair_cache is True or pair_cache is None:
        # 默认开：上一轮算过的对，这一轮内容没变就直接复用（连图标都不再下载）
        from . import pcache as PC
        pair_cache = PC.PairCache(enabled=bool(pair_cache is not False),
                                  with_icon=with_icon)
    if page == "download":
        deep = False
        file_budget, file_stop_on_hit = 2, True
    else:
        file_budget, file_stop_on_hit = MAX_FILE_CHECKS, False
    model = model or load_model()
    from . import guard as G
    from .sources import sanitize_item
    for _items in items_by_source.values():
        for it in _items[:G.MAX_ITEMS]:
            sanitize_item(it)
    items_by_source = {k: G.clamp_items(v, log=log) for k, v in items_by_source.items()}
    items_by_source = _dedupe_same_source(items_by_source, log)
    items_by_source = _ensure_ids(items_by_source, log)
    icon_cache = icon_cache if icon_cache is not None else {}

    dsu = _DSU()
    all_items = []
    for items in items_by_source.values():
        for it in items:
            dsu.add(it)
            all_items.append(it)

    cands = match_pairs(all_items, all_items, model=model, icon_cache=icon_cache,
                        with_icon=with_icon, log=log, deep=deep,
                        file_check=file_check, file_budget=file_budget,
                        file_stop_on_hit=file_stop_on_hit, pair_cache=pair_cache)

    for c in cands:
        if c["score"] < TH_SUSPECT:
            break
        ka, kb = (c["a"].source, c["a"].pid), (c["b"].source, c["b"].pid)
        if dsu.find(ka) == dsu.find(kb):
            continue
        dsu.union(ka, kb, c["score"], kind=c.get("kind", "model"),
                  tsim=(c.get("detail") or {}).get("title_sim", 1.0),
                  rename=bool(c.get("rename")))

    if pair_cache is not None and getattr(pair_cache, "enabled", False):
        pair_cache.flush()
        st = pair_cache.stats()
        if log and (st["hits"] or st["misses"]):
            log("配对缓存：复用 %d 对 / 新算 %d 对（复用率 %.0f%%，库内 %d 条）"
                % (st["hits"], st["misses"], st["reuse"] * 100, st["entries"]))

    entries = []
    seen_roots = set()
    pos = {}
    for k in list(dsu.parent):
        r = dsu.find(k)
        if r in seen_roots:
            continue
        seen_roots.add(r)
        members = dsu.items[r]
        conf = dsu.score.get(r, 1.0)
        if len(members) == 1:
            method, conf, kind = "single", 1.0, "single"
        else:
            # 护栏：只靠模型判断的簇，标题不像就一律降级为"疑似"。
            # 典型错并是 add-on 被并进本体（AnvilCraft ✕ AnvilCraft: Gravity Technology），
            # 两边标题是包含关系、特征上很像，但其实是两个模组。
            kind = dsu.kind.get(r) or "model"
            tsim = dsu.tsim.get(r, 1.0)
            rename_edge = dsu.rename.get(r, False)
            if kind == "model" and not rename_edge and (conf < 0.92 or tsim < 0.80):
                method = "suspect"
            else:
                method = "auto" if conf >= TH_AUTO else "suspect"
        authors = sorted({a for m in members for a in (m.authors or []) if a})
        entries.append({
            "authors": authors,
            "author_keys": sorted({N.norm_author(a) for m in members
                                   for a in (m.authors or []) if N.norm_author(a)}),
            "title": _pick_title(members),
            "confidence": round(conf, 4),
            "method": method,
            "kind": kind,
            "evidence": _best_evidence(cands, members),
            "sources": [_src(m) for m in sorted(members, key=lambda x: -x.downloads)],
        })

    entries.sort(key=lambda e: (-len(e["sources"]), -max(s["downloads"] for s in e["sources"])))
    # 排序后重建索引：related 里存的是最终展示顺序里的下标
    for i, e in enumerate(entries):
        for src in e["sources"]:
            pos[(src["source"], src["id"])] = i
    _link_related(entries, cands, pos)
    return entries


RELATION_TEXT = {"addon": "附加模组", "sibling": "同系列模组"}
LOOKALIKE_TEXT = "疑似冒名"


MAX_RELATED = 5     # 每条最多挂 5 个关联，避免"Create"下挂十几个附加模组刷屏


def _link_related(entries, cands, pos):
    """把被关系闸门挡下的配对记成 related，前端可以显示"同系列"，但绝不合并。

    方向有语义：从本体看是"附加模组"，从附加模组看是"所属本体"，
    同系列互为"同系列模组"。按相关度（标题相似）排序，多的截掉。
    """
    for e in entries:
        e["related"] = []
    bucket = {}
    for c in cands:
        if c.get("kind") != "different":
            continue
        ia, ib = pos.get((c["a"].source, c["a"].pid)), pos.get((c["b"].source, c["b"].pid))
        if ia is None or ib is None or ia == ib:
            continue
        rel = c.get("relation")
        tsim = (c.get("detail") or {}).get("title_sim") or 0.0
        # 标题短的那一侧是本体
        base_is_a = len(c["a"].title or "") <= len(c["b"].title or "")
        for x, y, is_base in ((ia, ib, base_is_a), (ib, ia, not base_is_a)):
            if rel == "addon":
                reason = RELATION_TEXT["addon"] if is_base else "所属本体"
            else:
                reason = RELATION_TEXT.get(rel, "相关")
            bucket.setdefault(x, {})[y] = (reason, tsim)
    for i, e in enumerate(entries):
        items = sorted(bucket.get(i, {}).items(),
                       key=lambda kv: (kv[1][0] != "附加模组", kv[1][0] != "所属本体", -kv[1][1]))
        for y, (reason, _) in items[:MAX_RELATED]:
            e["related"].append({"idx": y, "reason": reason, "title": entries[y]["title"]})
    _link_flags(entries, cands, pos)


def _link_flags(entries, cands, pos):
    """两件不进主结果、但启动器必须能告诉用户的事：

    lookalike  冒名对（名字只多了 official/port 这类词，作者不同）—— 绝不合并，双向标出
    same_name  同 slug 但作者对不上 —— 已合并，但要在 companion 里报备"请你确认"
    """
    for e in entries:
        e["lookalike"] = []
        e["same_name"] = []
        e["same_name_conflict"] = False
        e["idkey_conflict"] = False
    for c in cands:
        ia = pos.get((c["a"].source, c["a"].pid))
        ib = pos.get((c["b"].source, c["b"].pid))
        if ia is None or ib is None:
            continue
        if ia == ib:
            # 两侧已经并进同一条：同 slug 但作者对不上，属于"抢注/改名"待确认，
            # 只能挂在条目本身上（不存在左右两条可以互相指）
            if c.get("idkey_conflict"):
                entries[ia]["idkey_conflict"] = True
            if c.get("same_name"):
                entries[ia]["same_name_conflict"] = True
            continue
        if c.get("lookalike"):
            for x, y in ((ia, ib), (ib, ia)):
                if len(entries[x]["lookalike"]) < MAX_RELATED:
                    entries[x]["lookalike"].append({
                        "idx": y, "reason": LOOKALIKE_TEXT,
                        "extra": c["lookalike"], "title": entries[y]["title"]})
        elif c.get("idkey_conflict"):
            # 没合并：只是同一个标识词，但加载器/作者对不上 —— 明确告诉前端"这两个别当一件"
            for x, y in ((ia, ib), (ib, ia)):
                if len(entries[x]["same_name"]) < MAX_RELATED:
                    entries[x]["same_name"].append({"idx": y, "title": entries[y]["title"]})
        elif c.get("same_name"):
            for x, y in ((ia, ib), (ib, ia)):
                if len(entries[x]["same_name"]) < MAX_RELATED:
                    entries[x]["same_name"].append({"idx": y, "title": entries[y]["title"]})


def _best_evidence(cands, members):
    keys = {(m.source, m.pid) for m in members}
    for c in cands:
        if (c["a"].source, c["a"].pid) in keys and (c["b"].source, c["b"].pid) in keys:
            return c["evidence"]
    return []


def aggregate(mr_items, cf_items, model=None, icon_cache=None, with_icon=True, log=None):
    """两来源兼容入口。"""
    grouped = {}
    for it in list(mr_items) + list(cf_items):
        grouped.setdefault(it.source, []).append(it)
    return aggregate_multi(grouped, model=model, icon_cache=icon_cache,
                           with_icon=with_icon, log=log)


def _src(m):
    return {"source": m.source, "id": m.pid, "slug": m.slug, "title": m.title,
            "authors": list(m.authors or []),
            "url": m.url, "downloads": m.downloads, "icon_url": m.icon_url,
            "modid": m.modid, "hashes": m.hashes,
            "raw": m.raw or None, "raw_meta": m.raw_meta or None}


def _pick_title(members):
    """标题取"下载量最高的那个来源"给的标题。

    以前是"最长的优先"，这在有人恶意时可以劫持展示：随便挂一个超长的假标题，
    就能盖住正版的名字。下载量是平台自己的账，篡改它的成本远高于改标题。
    同样下载量时再退化成"信息量更大"的。
    """
    cand = [m for m in members if (m.title or "").strip()]
    if not cand:
        return ""
    best = max(cand, key=lambda m: (m.downloads or 0, len(m.title.strip())))
    return best.title.strip()
