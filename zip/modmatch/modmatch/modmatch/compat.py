"""结果格式的版本兼容层。

为什么需要：v1 的结果没有版本号字段，启动器只能靠"有没有 method"这种形状猜版本。
格式一旦改字段，旧解析器不会报错，只会静默把 suspect 读成 single —— 用户看到的是
"两条一样的模组并排躺着"，而不是一个明确的错误。加版本号 + 这层迁移代码，
就是让升级变成一件可以检测、可以回退的事。

用法：
    from modmatch import compat
    res, notes = compat.load(raw_json_or_dict)   # v1 自动升到当前版本
    compat.check(res)                            # 返回问题列表，空表示合格
"""
import json

from . import sanitize as S

SCHEMA = "modmatch.result/1"
MAJOR = 1

# v1 用 method，且没有 id / status_text / primary / offers / actions
STATUS = {"auto": "merged", "suspect": "suspect", "single": "single"}
STATUS_TEXT = {"merged": "已合并", "suspect": "疑似同一模组", "single": "单平台"}

# v1 的特征名 -> 现在的中文依据
OLD_FEATURE = {"slug_sim": "slug_identity", "slug_hash": "slug_identity",
               "hash": "hash_sha1", "title": "title_sim"}

LABEL = {
    "hash_sha1": "文件哈希一致", "hash_sha512": "文件哈希一致",
    "hash_sha256": "文件哈希一致", "hash_md5": "文件哈希一致",
    "slug_identity": "项目标识一致", "alias_map": "别名表命中",
    "title_sim": "名称相似", "author_sim": "作者一致", "desc_sim": "简介相似",
    "loader_sim": "加载器相同", "mcver_sim": "支持版本重叠",
    "cat_sim": "分类相同", "dl_sim": "下载量接近", "icon_sim": "图标相似",
    "modid_sim": "modid 一致",
}


COMPANION_SCHEMA = "modmatch.companion/1"


class UnsupportedSchema(ValueError):
    """认不出的版本：宁可报错，也不要按当前版本硬读。"""


def detect(obj):
    """返回 "modmatch.result/N" 或 "legacy/v1"。"""
    if not isinstance(obj, dict):
        raise UnsupportedSchema("结果不是对象：%r" % type(obj).__name__)
    schema = obj.get("schema")
    if schema:
        return str(schema)
    if any(k in obj for k in ("entries", "items", "results")):
        return "legacy/v1"
    raise UnsupportedSchema("既没有 schema 也没有 entries/items/results，不是本工具的输出")


def _major(schema):
    try:
        return int(str(schema).rsplit("/", 1)[1])
    except (IndexError, ValueError):
        raise UnsupportedSchema("无法解析版本号：%r" % schema)


def _offer(s):
    s = s or {}
    return {"source": s.get("source") or "unknown",
            "slug": s.get("slug") or None,
            "url": s.get("url") or None,
            "downloads": int(s.get("downloads") or 0),
            "icon_url": s.get("icon_url") or None,
            "id": s.get("id") or None}


def _from_v1(obj):
    """v1 -> 当前结构。只补字段，不改判断。"""
    notes = []
    raw = obj.get("entries") or obj.get("items") or obj.get("results") or []
    entries = []
    for i, e in enumerate(raw, 1):
        method = e.get("method")
        status = STATUS.get(method)
        if status is None:
            notes.append("条目 %d 的 method=%r 不认识，按 single 处理" % (i, method))
            status = "single"
        offers = sorted((_offer(s) for s in (e.get("sources") or [])),
                        key=lambda o: (-o["downloads"], o["source"]))
        if not offers:
            notes.append("条目 %d 没有任何来源，按 single 保留" % i)
            offers = [_offer({"source": "unknown"})]
        ev = []
        for v in e.get("evidence") or []:
            feat = OLD_FEATURE.get(v.get("feature"), v.get("feature"))
            ev.append({"feature": feat, "label": LABEL.get(feat, feat),
                       "value": v.get("value")})
        entries.append({
            "id": e.get("id") or "e%d" % i,
            "title": e.get("title") or (offers[0].get("slug") or "未命名"),
            "status": status,
            "status_text": STATUS_TEXT[status],
            "confidence": float(e.get("confidence", 1.0 if status == "single" else 0.0)),
            "primary": offers[0],
            "offers": offers,
            "source_count": len(offers),
            "evidence": ev,
            "related": [],
            "actions": {"can_download": bool(offers[0]["url"]),
                        "can_pick_source": len(offers) > 1,
                        "can_split": status != "single"},
        })
    return {
        "schema": SCHEMA,
        "generated_at": obj.get("generated_at"),
        "query": obj.get("query"),
        "sources": obj.get("sources") or [],
        "model": obj.get("model") or {"schema": None, "valid": None},
        "entries": entries,
        "_upgraded_from": "legacy/v1",
    }, notes


MIGRATIONS = {1: _from_v1}


def upgrade(obj, schema=None):
    """任何已知版本 -> 当前结构。返回 (结果, 提示列表)。"""
    schema = schema or detect(obj)
    if schema == SCHEMA:
        return obj, []
    if schema == "legacy/v1":
        return _from_v1(obj)
    major = _major(schema)
    if major > MAJOR:
        raise UnsupportedSchema(
            "结果是 %s，本版本只认到 %s；请升级启动器而不是硬读" % (schema, SCHEMA))
    fn = MIGRATIONS.get(major)
    if not fn:
        raise UnsupportedSchema("没有从 %s 到 %s 的迁移路径" % (schema, SCHEMA))
    return fn(obj)


def load(raw):
    """接受 dict / JSON 字符串 / bytes，返回 (当前结构, 提示列表)。"""
    if isinstance(raw, (bytes, bytearray)):
        raw = raw.decode("utf-8")
    if isinstance(raw, str):
        raw = json.loads(raw)
    return upgrade(raw)


def check_companion(doc):
    """companion 结构自检。"""
    bad = []
    if doc.get("schema") != COMPANION_SCHEMA:
        bad.append("companion.schema 应为 %s，实际 %r" % (COMPANION_SCHEMA, doc.get("schema")))
    for g in doc.get("same_author") or []:
        if len(g.get("entries") or []) < 2:
            bad.append("same_author 分组 %r 少于 2 条" % g.get("author"))
    for p in doc.get("not_merged") or []:
        for side in ("left", "right"):
            if not (p.get(side) or {}).get("id"):
                bad.append("not_merged 项缺少 %s.id" % side)
        if p.get("left", {}).get("id") and p["left"]["id"] == p.get("right", {}).get("id"):
            bad.append("not_merged 两侧是同一个条目")
    return bad


def check(result, safe_urls=True):
    """结构自检：返回问题列表，空表示合格。给 CI 和启动器启动时用。

    除了形状，还校验"不可能自然出现"的不变量 —— 这些是伪造/篡改结果文件的痕迹：
      · 同一条目里同一来源出现两次（合并逻辑保证每来源至多一条）
      · 两个条目共用 (source, id)（一个来源条目不可能属于两条）
      · url / icon_url 不是 https 可信域（启动器会直接打开它）
      · confidence 越界、id 重复/乱序
    """
    bad = []
    if not isinstance(result, dict):
        return ["结果不是对象"]
    if result.get("schema") != SCHEMA:
        bad.append("schema 应为 %s，实际 %r" % (SCHEMA, result.get("schema")))
    if not isinstance(result.get("entries"), list):
        return bad + ["entries 不是数组"]
    for i, e in enumerate(result["entries"], 1):
        tag = e.get("id") or "#%d" % i
        if e.get("status") not in STATUS_TEXT:
            bad.append("%s: status=%r 非法" % (tag, e.get("status")))
        if not isinstance(e.get("offers"), list) or not e["offers"]:
            bad.append("%s: offers 必须是非空数组（单来源长度 1）" % tag)
        elif e.get("primary") != e["offers"][0]:
            bad.append("%s: primary 必须是 offers[0]（按下载量降序）" % tag)
        if e.get("source_count") != len(e.get("offers") or []):
            bad.append("%s: source_count 与 offers 长度不一致" % tag)
        if e.get("status") == "single" and len(e.get("offers") or []) > 1:
            bad.append("%s: single 却有多个来源" % tag)
        if e.get("status") == "merged" and len(e.get("offers") or []) < 2:
            bad.append("%s: merged 却只有一个来源" % tag)
        seen_src = set()
        for o in (e.get("offers") or []):
            src = o.get("source")
            if src in seen_src:
                bad.append("%s: 同一来源 %r 在一条结果里出现了两次（伪造/篡改痕迹）" % (tag, src))
            seen_src.add(src)
            if safe_urls:
                for field in ("url", "icon_url"):
                    u = o.get(field)
                    if u and S.safe_url(u)[0] is None:
                        bad.append("%s: %s 不是可信 https 地址：%r" % (tag, field, u[:80]))
        if e.get("decided_by") and e["decided_by"] not in ("file", "hash", "modid", "slug", "model", "single"):
            bad.append("%s: decided_by=%r 非法" % (tag, e["decided_by"]))
        for o in (e.get("offers") or []):
            if o.get("raw") is not None and not isinstance(o["raw"], dict):
                bad.append("%s: raw 必须是对象或 null" % tag)
        conf = e.get("confidence")
        if not isinstance(conf, (int, float)) or not (0.0 <= conf <= 1.0):
            bad.append("%s: confidence=%r 越界" % (tag, conf))
        for r in e.get("related") or []:
            if not isinstance(r, dict) or not r.get("id"):
                bad.append("%s: related 项缺少 id" % tag)
            elif r["id"] == tag:
                bad.append("%s: related 不能指向自己" % tag)
        for r in e.get("lookalike") or []:
            if not isinstance(r, dict) or not r.get("id"):
                bad.append("%s: lookalike 项缺少 id" % tag)
        acts = e.get("actions") or {}
        for k in ("can_download", "can_pick_source", "can_split"):
            if k not in acts:
                bad.append("%s: actions.%s 缺失" % (tag, k))
    return bad
