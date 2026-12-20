#!/usr/bin/env python3
"""训练那个"轻量模型"：逻辑回归，10 个特征，10 个权重 + 1 个偏置。

为什么是它而不是神经网络：
- 参数量 21 个数字，权重文件 ~600 字节，可随启动器打包，零推理依赖；
- 每个分数都能拆成"哪几个特征在推"，出错了能人工调；
- 这个任务的特征本身就是人工设计好的强信号，深模型只会更难调试。
"""
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "..", "data", "pairs.jsonl")
OUT = os.path.join(HERE, "weights.json")
sys.path.insert(0, os.path.dirname(HERE))
from modmatch.features import FEATURES


EXTRA = []


def load():
    files = [DATA] + EXTRA
    raw = []
    for fp in files:
        with open(fp) as f:
            raw += [json.loads(l) for l in f if l.strip()]
    # 同一个 (MR,CF) 对可能在多个查询里重复出现，先去重，避免验证集里出现训练集的原样副本
    seen, rows = set(), []
    for r in raw:
        k = (r["mr"][1], r["cf"][1])
        if k in seen:
            continue
        seen.add(k)
        rows.append(r)
    if len(rows) != len(raw):
        print("去重：%d -> %d 条" % (len(raw), len(rows)))
    X = np.array([r["x"] for r in rows], dtype=np.float64)
    if X.shape[1] != len(FEATURES):
        raise SystemExit("特征列错位: 数据集 %d 列, FEATURES %d 个。请重跑 build_dataset.py"
                         % (X.shape[1], len(FEATURES)))
    y = np.array([r["label"] for r in rows], dtype=np.float64)
    g = np.array([r["seed"] for r in rows])
    return X, y, g


def group_split(g, holdout_frac=0.25, seed=7):
    """按 seed 分组切分，避免同一模组的正负样本同时出现在训练/验证。"""
    rng = np.random.RandomState(seed)
    seeds = np.unique(g)
    rng.shuffle(seeds)
    n = max(1, int(len(seeds) * holdout_frac))
    ho = set(seeds[:n])
    te = np.array([s in ho for s in g])
    return ~te, te


def fit(X, y, epochs=4000, lr=0.18, l2=3e-3):
    n, d = X.shape
    pos = max(y.sum(), 1)
    neg = max(n - y.sum(), 1)
    wpos = n / (2 * pos)
    wneg = n / (2 * neg)
    sw = np.where(y > 0.5, wpos, wneg)

    mu, sd = X.mean(0), X.std(0)
    sd[sd < 1e-6] = 1.0
    Z = (X - mu) / sd

    w = np.zeros(d)
    b = 0.0
    for _ in range(epochs):
        p = 1 / (1 + np.exp(-(Z @ w + b)))
        grad = ((p - y) * sw)
        gw = Z.T @ grad / n + l2 * w
        gb = grad.mean()
        w -= lr * gw
        b -= lr * gb
    return w, b, mu, sd


def metrics(y, p, thr=0.5):
    yhat = (p >= thr).astype(float)
    acc = (yhat == y).mean()
    tp = ((yhat == 1) & (y == 1)).sum()
    fp = ((yhat == 1) & (y == 0)).sum()
    fn = ((yhat == 0) & (y == 1)).sum()
    prec = tp / max(tp + fp, 1)
    rec = tp / max(tp + fn, 1)
    f1 = 2 * prec * rec / max(prec + rec, 1e-9)
    # AUC
    order = np.argsort(p)
    ranks = np.empty_like(order, dtype=np.float64)
    ranks[order] = np.arange(1, len(p) + 1)
    npos = max((y == 1).sum(), 1)
    nneg = max((y == 0).sum(), 1)
    auc = (ranks[y == 1].sum() - npos * (npos + 1) / 2) / (npos * nneg)
    return dict(acc=acc, precision=prec, recall=rec, f1=f1, auc=auc)


def main():
    global EXTRA, DATA, OUT
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", default=DATA)
    ap.add_argument("--extra", nargs="*", default=[])
    ap.add_argument("--out", default=OUT)
    a = ap.parse_args()
    DATA = a.data
    OUT = a.out
    EXTRA = a.extra
    X, y, g = load()
    tr, te = group_split(g)
    w, b, mu, sd = fit(X[tr], y[tr])

    ptr = 1 / (1 + np.exp(-(((X[tr] - mu) / sd) @ w + b)))
    pte = 1 / (1 + np.exp(-(((X[te] - mu) / sd) @ w + b)))
    m_tr, m_te = metrics(y[tr], ptr), metrics(y[te], pte)

    print("样本 %d（训练 %d / 验证 %d），正样本占比 %.2f%%"
          % (len(y), tr.sum(), te.sum(), 100 * y.mean()))
    print("训练集: " + "  ".join("%s=%.3f" % kv for kv in m_tr.items()))
    print("验证集: " + "  ".join("%s=%.3f" % kv for kv in m_te.items()))
    print("\n特征权重（标准化后，可直接看相对重要性）:")
    for name, wi in sorted(zip(FEATURES, w), key=lambda t: -abs(t[1])):
        print("  %-11s %+.3f" % (name, wi))

    model = {
        "features": FEATURES,
        "mean": [round(float(x), 6) for x in mu],
        "std": [round(float(x), 6) for x in sd],
        "w": [round(float(x), 6) for x in w],
        "b": round(float(b), 6),
        "meta": {
            "version": "1.0-logreg",
            "n_params": len(FEATURES) + len(FEATURES) * 2 + 1,
            "trained_on": os.path.basename(DATA),
            "n_samples": int(len(y)),
            "n_train": int(tr.sum()),
            "n_valid": int(te.sum()),
            "valid": {k: round(float(v), 4) for k, v in m_te.items()},
            "train": {k: round(float(v), 4) for k, v in m_tr.items()},
            "labeling": "weak-supervision (same-name consensus)",
        },
    }
    with open(OUT, "w") as f:
        json.dump(model, f, ensure_ascii=False, indent=1)
    print("\n权重已写入 %s（%d 字节）" % (os.path.abspath(OUT), os.path.getsize(OUT)))


if __name__ == "__main__":
    main()
