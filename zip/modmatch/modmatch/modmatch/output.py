"""输出格式：给启动器用的稳定 schema + 给人看的文本渲染。

设计原则
1. **带版本号**：`schema: "modmatch.result/1"`。以后加字段只升次要位，删改字段才升主版本，
   启动器可以据此拒绝解析不认识的版本，而不是静默读错字段。
2. **双形态**：`entries` 是权威数据，`offers` 是"这条模组在哪些平台能下"。
   单来源条目也有 offers（长度 1），前端不用写两套渲染。
3. **状态只有三个**：`merged` / `suspect` / `single`。`suspect` 必须能被用户拆开，
   所以带 `actions.can_split`。
4. **可解释**：`evidence` 只给对分数贡献最大的 3 个特征，且带中文 `label`，
   前端不需要自己维护一份特征名到文案的映射。
5. **字段可为 null 但不可缺失**：`url` / `icon_url` 取不到就是 null，保证反序列化稳定。
"""
import time

SCHEMA = "modmatch.result/1"
COMPANION_SCHEMA = "modmatch.companion/1"

STATUS = {"auto": "merged", "suspect": "suspect", "single": "single"}

FEATURE_LABEL = {
    "file_sha1_same": "平台声明的文件哈希一致（未下载）",
    "file_name_size_same": "文件名与字节数一致（未下载）",
    "hash_sha1": "文件哈希一致",
    "hash_sha512": "文件哈希一致",
    "hash_sha256": "文件哈希一致",
    "hash_md5": "文件哈希一致",
    "slug_identity": "项目标识一致",
    "alias_map": "别名表命中",
    "title_sim": "名称相似",
    "author_sim": "作者一致",
    "desc_sim": "简介相似",
    "loader_sim": "加载器相同",
    "mcver_sim": "支持版本重叠",
    "cat_sim": "分类相同",
    "dl_sim": "下载量接近",
    "icon_sim": "图标相似",
    "modid_sim": "modid 一致",
    "content_same": "内容指纹一致",
    "content_diff": "内容指纹不同",
    "idkey_loader_conflict": "同名但加载器/作者对不上",
    "name_lookalike": "疑似冒名（名字只多了官方/搬运词）",
}

STATUS_TEXT = {"merged": "已合并", "suspect": "疑似同一模组", "single": "单平台"}


DECIDED_BY_TEXT = {
    "file": "平台声明的文件指纹一致（未下载任何文件）",
    "hash": "文件哈希一致",
    "modid": "内容指纹一致（modid / pack.mcmeta / shader 清单 / 世界名）",
    "slug": "项目标识/别名一致",
    "model": "模型判定",
    "single": "单平台，无需判定",
}


def _offer(src):
    return {
        "source": src["source"],
        "slug": src.get("slug") or None,
        "url": src.get("url") or None,
        "downloads": src.get("downloads") or 0,
        "icon_url": src.get("icon_url") or None,
        "id": src.get("id") or None,
        # 平台原文：维护时对照用，不参与任何判定（已在入口净化+截断）
        "raw": src.get("raw") or None,
        "raw_meta": src.get("raw_meta") or None,
    }


def build(query, entries, sources=None, model_meta=None, generated_at=None):
    """把 matcher 的 entries 转成对外的稳定结构。"""
    out = {
        "schema": SCHEMA,
        "generated_at": generated_at or time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "query": query,
        "sources": sources or [],
        "model": {"schema": model_meta.get("version") if model_meta else None,
                  "valid": (model_meta or {}).get("valid")},
        "entries": [],
    }
    for i, e in enumerate(entries, 1):
        status = STATUS.get(e["method"], "single")
        offers = sorted((_offer(s) for s in e["sources"]),
                        key=lambda o: (-o["downloads"], o["source"]))
        out["entries"].append({
            "id": "e%d" % i,
            "title": e["title"],
            "status": status,
            "status_text": STATUS_TEXT[status],
            "confidence": round(float(e["confidence"]), 4),
            # 这条是"靠什么并起来的"：hash / slug(含别名) / model / single
            "decided_by": e.get("kind") or ("single" if e["method"] == "single" else "model"),
            "decided_by_text": DECIDED_BY_TEXT.get(
                e.get("kind") or ("single" if e["method"] == "single" else "model"), "未知"),
            "primary": offers[0],
            "offers": offers,
            "source_count": len(offers),
            "evidence": [{"feature": v["feature"],
                          "label": FEATURE_LABEL.get(v["feature"], v["feature"]),
                          "value": v["value"]} for v in (e.get("evidence") or [])],
            # 同系列 / 附加模组：明确是"两个模组"，只做提示，不参与合并
            "related": [{"id": "e%d" % (r["idx"] + 1), "reason": r["reason"],
                         "title": r["title"]} for r in (e.get("related") or [])],
            # 冒名对：名字近似但作者不同，**没有合并**，前端应显示"疑似冒名，请勿混用"
            "lookalike": [{"id": "e%d" % (r["idx"] + 1), "reason": r["reason"],
                           "extra": r.get("extra") or [], "title": r["title"]}
                          for r in (e.get("lookalike") or [])],
            # 有人跟你用同一个 slug 但作者对不上：并了，但请人工确认是不是抢注
            "needs_review": bool(e.get("same_name") or e.get("same_name_conflict")
                                   or e.get("idkey_conflict")),
            "actions": {
                "can_download": bool(offers[0]["url"]),
                "can_pick_source": len(offers) > 1,
                "can_split": status != "single",
            },
        })
    return out


def build_companion(result, entries):
    """主结果之外的第二份 JSON：同作者 / 未合并的兄弟模组。

    为什么要单独一份：主结果是"要给你什么"，这份是"为什么某两个像的东西没并"。
    混在一条列表里，用户会以为系统在瞎判；拆开成两份，启动器可以只在用户
    展开"同作者其它模组"时才读它。

    内容：
      same_author  同一作者（规范化后同名）名下 >=2 个条目的分组
      not_merged   被关系闸门挡下的配对（附加模组 / 同系列），含是否同作者
    """
    by_id = {e["id"]: e for e in result["entries"]}
    pos = {e["id"]: i for i, e in enumerate(result["entries"])}

    groups = {}
    for i, e in enumerate(entries):
        eid = "e%d" % (i + 1)
        for k in e.get("author_keys") or []:
            groups.setdefault(k, []).append(eid)

    same_author = []
    for k, ids in sorted(groups.items()):
        if len(ids) < 2:
            continue
        display = next((a for e in (by_id[i] for i in ids) for a in [None] if a), None)
        titles = [by_id[i]["title"] for i in ids]
        if len({t.strip().lower() for t in titles}) < 2:
            continue          # 全同名就是同一个模组的分装，不叫"异名"
        raw = next((e.get("authors") or [] for e in entries
                    if (e.get("author_keys") or []) and k in e["author_keys"]), [])
        same_author.append({
            "author": (raw[0] if raw else k),
            "author_key": k,
            "entries": [{"id": i, "title": by_id[i]["title"],
                         "status": by_id[i]["status"],
                         "source_count": by_id[i]["source_count"]} for i in ids],
        })

    lookalike, same_name = [], []
    for i, e in enumerate(entries):
        if e.get("same_name_conflict"):
            same_name.append({
                "entry": "e%d" % (i + 1),
                "title": e.get("title"),
                "authors": e.get("authors") or [],
                "reason": "项目标识一致但各来源作者对不上",
                "note": "已合并；若确认是抢注，请用 --no-merge 或本地黑名单拆开",
            })
    for i, e in enumerate(entries):
        left = "e%d" % (i + 1)
        for r in e.get("lookalike") or []:
            right = "e%d" % (r["idx"] + 1)
            key = (left, right)
            if (right, left) in {(x["left"]["id"], x["right"]["id"]) for x in lookalike}:
                continue
            lookalike.append({
                "left": {"id": left, "title": by_id[left]["title"]},
                "right": {"id": right, "title": by_id[right]["title"]},
                "reason": r["reason"],
                "extra": r.get("extra") or [],
                "same_author": False,
            })
        for r in e.get("same_name") or []:
            right = "e%d" % (r["idx"] + 1)
            if (right, left) in {(x["left"]["id"], x["right"]["id"]) for x in same_name}:
                continue
            same_name.append({
                "left": {"id": left, "title": by_id[left]["title"]},
                "right": {"id": right, "title": by_id[right]["title"]},
                "reason": "项目标识一致，但加载器不重叠且作者对不上（未合并，等 jar 定案）"
                      if e.get("idkey_conflict") else "项目标识一致但作者对不上",
                "note": "已合并；若确认是抢注，请用 --no-merge 或本地黑名单拆开",
            })

    not_merged, seen = [], set()
    for i, e in enumerate(entries):
        left = "e%d" % (i + 1)
        for r in e.get("related") or []:
            right = "e%d" % (r["idx"] + 1)
            key = frozenset((left, right))
            if key in seen:
                continue
            seen.add(key)
            la = set(entries[pos[left]].get("author_keys") or [])
            lb = set(entries[pos[right]].get("author_keys") or [])
            not_merged.append({
                "left": {"id": left, "title": by_id[left]["title"]},
                "right": {"id": right, "title": by_id[right]["title"]},
                "reason": r["reason"],
                "same_author": bool(la & lb),
            })

    return {
        "schema": COMPANION_SCHEMA,
        "generated_at": result.get("generated_at"),
        "query": result.get("query"),
        "main_schema": result.get("schema"),
        "same_author": same_author,
        "not_merged": not_merged,
        "name_lookalike": lookalike,
        "same_name": same_name,
        "stats": {"same_author_groups": len(same_author),
                  "not_merged_pairs": len(not_merged),
                  "name_lookalike_pairs": len(lookalike),
                  "same_name_pairs": len(same_name)},
    }


def render_text(result, width=42):
    """人看的窄版文本：一行一条，缩进给来源和依据。"""
    lines = []
    stat = " ｜ ".join("%s %d 条" % (s["source"], s["count"]) for s in result["sources"])
    lines.append('查询 %r ｜ %s ｜ 合并后 %d 条' % (result["query"], stat, len(result["entries"])))
    lines.append("")
    for e in result["entries"]:
        mark = "●" if e["source_count"] > 1 else "○"
        lines.append("%s %-6s %.2f  %s" % (mark, e["status_text"], e["confidence"],
                                           _clip(e["title"], width)))
        lines.append("        " + " + ".join("%s:%s" % (o["source"], o["slug"] or o["id"])
                                             for o in e["offers"]))
        if e["evidence"]:
            lines.append("        " + "、".join(
                "%s %.2f" % (v["label"], v["value"]) for v in e["evidence"]))
        if e.get("related"):
            lines.append("        · " + "；".join(
                "%s %s" % (r["reason"], _clip(r["title"], 24)) for r in e["related"][:3]))
    return "\n".join(lines)


def render_markdown(result):
    """贴到文档/公告里用的表格。"""
    rows = ["| # | 状态 | 置信度 | 名称 | 来源 | 依据 | 关联 |",
            "|---|---|---|---|---|---|---|"]
    for i, e in enumerate(result["entries"], 1):
        srcs = " / ".join("[%s](%s)" % (o["source"], o["url"]) if o["url"] else o["source"]
                          for o in e["offers"])
        ev = "、".join(v["label"] for v in e["evidence"]) or "—"
        rel = "、".join("%s（%s）" % (r["title"], r["reason"]) for r in (e.get("related") or [])) or "—"
        rows.append("| %d | %s | %.2f | %s | %s | %s | %s |"
                    % (i, e["status_text"], e["confidence"], e["title"].replace("|", "\\|"),
                       srcs, ev, rel.replace("|", "\\|")))
    return "\n".join(rows)


def _clip(s, n):
    s = s or ""
    return s if len(s) <= n else s[:n - 1] + "…"
