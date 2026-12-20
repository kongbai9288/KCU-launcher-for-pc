"""完整性校验：权重文件、别名表、结果文件都可能被改。

为什么要做这个：模型只有 21 个参数，权重文件 900 字节。
把 `title_sim` 的权重从 1.43 改成 40，模型就会把所有有共同词的模组判成同一个 ——
攻击者拿到写权限，不需要改代码，改一个 JSON 就能让启动器静默错并，
用户看到的只是"聚合有点怪"。**内部渗透**恰恰是这种最省事的路径。

所以：权重与别名表带摘要（`train/INTEGRITY.json`），加载时比对；
同时做结构断言（维度、特征名、权重范围），挡住"没换摘要但内容畸形"的情况。
`MODMATCH_STRICT=1` 时任何不一致直接拒绝加载，默认只警告（避免旧部署起不来）。
"""
import hashlib
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
WEIGHTS = os.path.join(ROOT, "train", "weights.json")
ALIAS = os.path.join(ROOT, "data", "alias_map.json")
SEAL = os.path.join(ROOT, "train", "INTEGRITY.json")

MAX_ABS_WEIGHT = 6.0        # 单个权重超过这个量级基本可以确定被人动过
ALIAS_MAX_GROUPS = 5000     # 别名表异常膨胀 = 有人在用别名表强推合并


class IntegrityError(RuntimeError):
    pass


def digest(obj):
    """对象摘要：排序键 + 紧凑分隔符，保证同样的内容得到同样的值。"""
    raw = json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def _load_json(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def seal(root=None):
    """生成/更新摘要文件。只在维护者发布新权重时跑。"""
    seal_path = SEAL if root is None else os.path.join(root, "train", "INTEGRITY.json")
    w_path = WEIGHTS if root is None else os.path.join(root, "train", "weights.json")
    a_path = ALIAS if root is None else os.path.join(root, "data", "alias_map.json")
    out = {"schema": "modmatch.integrity/1",
           "weights": digest(_load_json(w_path)),
           "alias": digest(_load_json(a_path))}
    with open(seal_path, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
    return out


def check_model(model, features=None):
    """结构断言。维度错必须硬失败 —— 维度错会静默给出垃圾分数。"""
    if not isinstance(model, dict):
        raise IntegrityError("权重文件不是对象")
    feats = model.get("features")
    if not isinstance(feats, list) or not feats:
        raise IntegrityError("权重文件缺少 features")
    if features is not None and list(feats) != list(features):
        raise IntegrityError("特征顺序/名称与代码不一致：%r" % (feats,))
    for k in ("w", "mean", "std"):
        v = model.get(k)
        if not isinstance(v, list) or len(v) != len(feats):
            raise IntegrityError("%s 维度不等于特征数" % k)
        for x in v:
            if not isinstance(x, (int, float)) or x != x:
                raise IntegrityError("%s 里有非数值" % k)
    for w in model["w"]:
        if abs(w) > MAX_ABS_WEIGHT:
            raise IntegrityError("权重 %.3f 超出合理范围（疑似被篡改）" % w)
    b = model.get("b", 0.0)
    if not isinstance(b, (int, float)) or abs(b) > 30:
        raise IntegrityError("偏置异常：%r" % (b,))
    return True


def check_alias(alias):
    """别名表体检：结构、分组、以及"一条 slug 不许出现在两组里"。

    支持两种形状：`{"groups": [[...], ...]}` 与扁平的 `{"source:slug": 组号}`。
    以 `_` 开头的键是注释，跳过。
    """
    if not isinstance(alias, dict):
        raise IntegrityError("别名表不是对象")
    if "groups" in alias:
        groups = alias["groups"]
        if not isinstance(groups, list):
            raise IntegrityError("groups 不是数组")
        if len(groups) > ALIAS_MAX_GROUPS:
            raise IntegrityError("别名组 %d 个，异常膨胀" % len(groups))
        seen = {}
        for gi, g in enumerate(groups):
            if not isinstance(g, list) or len(g) < 2:
                raise IntegrityError("第 %d 组不是至少 2 项的数组" % gi)
            for key in g:
                if not isinstance(key, str) or ":" not in key:
                    raise IntegrityError("别名条目格式错误：%r" % (key,))
                k = key.strip().lower()
                if k in seen:
                    raise IntegrityError("%s 同时出现在第 %d 和第 %d 组" % (k, seen[k], gi))
                seen[k] = gi
        return True
    alias = {k: v for k, v in alias.items() if not str(k).startswith("_")}
    if len(alias) > ALIAS_MAX_GROUPS * 20:
        raise IntegrityError("别名表条目 %d 条，异常膨胀" % len(alias))
    groups = {}
    for key, gid in alias.items():
        if not isinstance(key, str) or ":" not in key:
            raise IntegrityError("别名键格式错误：%r" % (key,))
        if not isinstance(gid, (int, str)):
            raise IntegrityError("别名组号类型错误：%r" % (gid,))
        groups.setdefault(str(gid), set()).add(key)
    if len(groups) > ALIAS_MAX_GROUPS:
        raise IntegrityError("别名组 %d 个，异常膨胀" % len(groups))
    for gid, keys in groups.items():
        if len(keys) < 2:
            raise IntegrityError("别名组 %s 只有 1 项，没有意义（可能是注水）" % gid)
    return True


def verify(root=None, strict=None, checks=None):
    """比对摘要 + 体检。返回 (ok, 报告 dict)。"""
    if strict is None:
        strict = os.environ.get("MODMATCH_STRICT") == "1"
    w_path = WEIGHTS if root is None else os.path.join(root, "train", "weights.json")
    a_path = ALIAS if root is None else os.path.join(root, "data", "alias_map.json")
    s_path = SEAL if root is None else os.path.join(root, "train", "INTEGRITY.json")
    rep = {"weights": "skip", "alias": "skip", "sealed": False, "problems": []}

    try:
        w = _load_json(w_path)
        from . import features as F
        checks_ok = check_model(w, F.FEATURES)
        rep["weights"] = "ok" if checks_ok else "bad"
    except Exception as e:
        rep["weights"] = "error"
        rep["problems"].append("weights: %s" % e)
        w = None

    try:
        a = _load_json(a_path)
        rep["alias"] = "ok" if check_alias(a) else "bad"
    except Exception as e:
        rep["alias"] = "error"
        rep["problems"].append("alias: %s" % e)
        a = None

    if os.path.exists(s_path):
        rep["sealed"] = True
        try:
            seal_data = _load_json(s_path)
            if w is not None and seal_data.get("weights") != digest(w):
                rep["problems"].append("weights: 摘要与 INTEGRITY.json 不一致（文件被改过）")
            if a is not None and seal_data.get("alias") != digest(a):
                rep["problems"].append("alias: 摘要与 INTEGRITY.json 不一致（文件被改过）")
        except Exception as e:
            rep["problems"].append("integrity file: %s" % e)

    ok = not rep["problems"]
    if not ok and strict:
        raise IntegrityError("; ".join(rep["problems"]))
    return ok, rep
