"""Range 片段读取 vs 整包下载：modid 必须一致，体积必须小得多。"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import jar as J
from modmatch import mirror, sources as S

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data")


def main():
    so = json.load(open(os.path.join(DATA, "stress_sodium.json")))
    cr = json.load(open(os.path.join(DATA, "stress_create.json")))
    picks = []
    for t, d in (("sodium", so["sodium"]), ("carpet", so["carpet"]), ("create", cr)):
        for r in d["modrinth"][:4]:
            picks.append(("modrinth", str(r["pid"]), r["title"]))
        for r in d["curseforge"][:4]:
            picks.append(("curseforge", str(r["pid"]), r["title"]))
    rows = []
    for src, pid, title in picks:
        f = J._mr_file(pid) if src == "modrinth" else J._cf_file(pid)
        if not f or not f.get("url"):
            print("跳过 %-28s 没有直链" % title[:28])
            continue
        t0 = time.time()
        try:
            texts, info = J.read_meta_range(f["url"])
            rids = J.meta_from_texts(texts)["ids"] if texts else []
            rt = time.time() - t0
        except Exception as e:
            rids, info, rt = [], {"fallback": str(e)[:60]}, time.time() - t0
        t0 = time.time()
        blob, _ = mirror.download("curseforge" if src == "curseforge" else "modrinth",
                                  cf_mod=pid, cf_file=f, modrinth_file=f,
                                  timeout=60, tries=2, max_bytes=J.MAX_JAR_BYTES)
        ft = time.time() - t0
        fids = J.parse_meta(blob)["ids"]
        size = f.get("size") or len(blob)
        ok = (rids == fids) if fids else None
        rows.append({"src": src, "pid": pid, "title": title, "size": size,
                     "range_ids": rids, "full_ids": fids, "same": ok,
                     "range_s": round(rt, 2), "full_s": round(ft, 2)})
        print("%-9s %-28s %6.1fMB  range=%s(%0.1fs)  full=%s(%0.1fs)  %s"
              % (src, title[:28], size / 1048576.0, rids, rt, fids, ft,
                 "一致" if ok else ("不一致!!" if ok is False else "无法比对")))
    json.dump(rows, open(os.path.join(DATA, "range_equiv.json"), "w"),
              ensure_ascii=False, indent=1)
    good = [r for r in rows if r["same"] is not None]
    print("\n可比 %d 条，一致 %d 条" % (len(good), sum(1 for r in good if r["same"])))


if __name__ == "__main__":
    main()
