#!/usr/bin/env python3
"""命令行入口：一次查询，任意多个来源，聚合成一份结果。

    python3 -m modmatch "sodium"
    python3 -m modmatch "sodium" --sources modrinth,kbs
    python3 -m modmatch "jei" --format json          # 结构化（带 schema 版本）
    python3 -m modmatch "jei" --format md            # 贴文档/GitHub 用表格
    python3 -m modmatch "create" --no-icon           # 跳过图标，最快
    python3 -m modmatch --upgrade old.json           # 把 v1 结果升到当前格式
    python3 -m modmatch --check old.json             # 只做结构自检
"""
import argparse
import json
import sys

from . import compat, output
from .matcher import aggregate_multi, load_model
from .sources import SourceError, load_sources


def run(query, limit=8, with_icon=True, fmt="text", sources=None, config=None,
        companion=None, deep=False, ptype="mod", file_check=True, page="search",
        show_stats=False, pair_cache=None):
    msgs, src_meta = [], []
    from . import integrity as I
    ok, rep = I.verify()
    if not ok:
        msgs.extend("完整性: " + p for p in rep["problems"])
    model = load_model()
    srcs = load_sources(config_path=config, only=sources)

    grouped = {}
    for sid, src in srcs.items():
        display = getattr(src, "display", sid)
        try:
            items = src.fetch(query, limit=limit, ptype=ptype)
            status = "ok"
        except SourceError as e:
            items, status = [], "error"
            msgs.append("%s 失败: %s" % (display, e))
        except Exception as e:                     # 单个来源挂掉不该拖垮整次搜索
            items, status = [], "error"
            msgs.append("%s 异常: %s" % (display, type(e).__name__))
        grouped[sid] = items
        src_meta.append({"id": sid, "source": display, "count": len(items), "status": status})

    entries = aggregate_multi(grouped, model=model, with_icon=with_icon, log=msgs.append,
                              deep=deep, file_check=file_check, page=page,
                              pair_cache=pair_cache)
    result = output.build(query, entries, sources=src_meta, model_meta=model.get("meta"))
    bad = compat.check(result)          # 自己吐出去的东西先自检一遍
    if bad:
        msgs.extend("结果自检: " + b for b in bad)

    if companion:
        comp = output.build_companion(result, entries)
        bad = compat.check_companion(comp)
        if bad:
            msgs.extend("companion 自检: " + b for b in bad)
        with open(companion, "w", encoding="utf-8") as f:
            json.dump(comp, f, ensure_ascii=False, indent=1)
        # 主结果里留个指针，启动器据此判断"还有一份兄弟文件"
        result["companion"] = {"schema": comp["schema"],
                               "file_schema": comp["schema"],
                               "same_author_groups": comp["stats"]["same_author_groups"],
                               "not_merged_pairs": comp["stats"]["not_merged_pairs"],
                               "name_lookalike_pairs": comp["stats"]["name_lookalike_pairs"],
                               "same_name_pairs": comp["stats"]["same_name_pairs"]}
        msgs.append("companion 已写出: %s（同作者 %d 组，未合并 %d 对，冒名 %d 对）"
                    % (companion, comp["stats"]["same_author_groups"],
                       comp["stats"]["not_merged_pairs"],
                       comp["stats"]["name_lookalike_pairs"]))

    if fmt == "json":
        print(json.dumps(result, ensure_ascii=False, indent=1))
    elif fmt == "md":
        print(output.render_markdown(result))
    else:
        print(output.render_text(result))

    if show_stats:
        from . import sources as _S
        st = _S.get_stats()
        msgs.append("本次查询：HTTP %d 次（重试 %d），下行 %.1f KB（解压后 %.1f KB）"
                    % (st["requests"], st["retries"], st["wire"] / 1024.0,
                       st["bytes"] / 1024.0))
    for m in msgs:
        print("· " + m, file=sys.stderr)
    return result


def main(argv=None):
    p = argparse.ArgumentParser(prog="modmatch", description="多平台模组聚合")
    p.add_argument("query", nargs="?")
    p.add_argument("--upgrade", metavar="FILE",
                   help="读取一份旧结果（v1 或当前版本），输出当前格式的 JSON")
    p.add_argument("--check", metavar="FILE", help="只做结构自检，有问题则非零退出")
    p.add_argument("--verify", action="store_true",
                   help="只校验权重/别名表完整性与摘要，然后退出")
    p.add_argument("--seal", action="store_true",
                   help="（维护者）重新生成 train/INTEGRITY.json 摘要")
    p.add_argument("--limit", type=int, default=8)
    p.add_argument("--type", default="mod", choices=["mod", "modpack", "resourcepack", "shader",
                                                     "world", "datapack", "plugin"],
                   help="项目类型：mod / modpack / resourcepack（材质包）/ shader（光影）/ world（世界）/ datapack / plugin")
    p.add_argument("--no-icon", action="store_true", help="跳过图标特征（更快，弱化视觉证据）")
    p.add_argument("--file-check", dest="file_check", action="store_true", default=True,
                   help="用平台 files 接口的 sha1/大小/文件名定案（默认开：只读 JSON，不下载文件）")
    p.add_argument("--no-file-check", dest="file_check", action="store_false",
                   help="关掉文件指纹核对（离线/极简模式）")
    p.add_argument("--deep", action="store_true",
                   help="（离线巡检用）对'差一点定案'的对下载文件读内容指纹；下载页不要开")
    p.add_argument("--no-pair-cache", dest="pair_cache", action="store_false", default=None,
                   help="关掉配对判决缓存（调试/复现时用；默认开，内容变了的对会自动重算）")
    p.add_argument("--page", choices=["search", "download"], default="search",
                   help="search=搜索列表（核 8 对文件指纹）/ download=下载页（只核 2 对、命中即停、强制不开 deep）")
    p.add_argument("--stats", action="store_true",
                   help="把这次查询打了几个接口、传了多少字节打到 stderr")
    p.add_argument("--format", choices=["text", "json", "md"], default="text")
    p.add_argument("--sources", help="只启用这些来源 id，逗号分隔")
    p.add_argument("--config", help="sources.json 路径")
    p.add_argument("--companion", nargs="?", const="modmatch.companion.json",
                   metavar="FILE",
                   help="额外写出一份 companion.json（同作者 / 未合并兄弟模组），默认 modmatch.companion.json")
    a = p.parse_args(argv)
    deep = bool(getattr(a, "deep", False))

    if a.seal:
        from . import integrity as I
        print(json.dumps(I.seal(), ensure_ascii=False, indent=1))
        return 0

    if a.verify:
        from . import integrity as I
        ok, rep = I.verify(strict=False)
        print(json.dumps(rep, ensure_ascii=False, indent=1))
        print("✓ 完整" if ok else "✗ %d 处问题" % len(rep["problems"]))
        return 0 if ok else 1

    if a.upgrade or a.check:
        with open(a.upgrade or a.check, encoding="utf-8") as f:
            res, notes = compat.load(f.read())
        bad = compat.check(res)
        if a.check:
            for b in bad:
                print("✗ " + b)
            print("✓ 结构合格" if not bad else "✗ %d 处问题" % len(bad))
            return 1 if bad else 0
        print(json.dumps(res, ensure_ascii=False, indent=1))
        for n in notes:
            print("· " + n, file=sys.stderr)
        return 0

    if not a.query:
        p.error("需要一个查询词，或使用 --upgrade/--check")
    run(a.query, limit=a.limit, with_icon=not a.no_icon, fmt=a.format,
        sources=a.sources, config=a.config, companion=a.companion, deep=deep,
        ptype=getattr(a, "type", "mod"), file_check=getattr(a, "file_check", True),
        page=getattr(a, "page", "search"), show_stats=bool(getattr(a, "stats", False)),
        pair_cache=getattr(a, "pair_cache", None))
    return 0


if __name__ == "__main__":
    sys.exit(main())
