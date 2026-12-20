"""量一下：片段读取到底少读多少、快多少。"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import jar as J

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data")


def main():
    cr = json.load(open(os.path.join(DATA, "stress_create.json")))
    so = json.load(open(os.path.join(DATA, "stress_sodium.json")))
    picks = [("curseforge", str(r["pid"]), r["title"]) for r in cr["curseforge"][:6]]
    picks += [("modrinth", str(r["pid"]), r["title"]) for r in so["sodium"]["modrinth"][:4]]
    rows = []
    for src, pid, title in picks:
        f = J._cf_file(pid) if src == "curseforge" else J._mr_file(pid)
        if not f or not f.get("url"):
            continue
        t = time.time()
        try:
            texts, info = J.read_meta_range(f["url"])
            ids = J.meta_from_texts(texts)["ids"] if texts else []
            err = None
        except Exception as e:
            ids, info, err = [], {}, "%s:%s" % (type(e).__name__, str(e)[:50])
        sec = time.time() - t
        size = f.get("size") or 0
        rows.append({"src": src, "pid": pid, "title": title, "size": size,
                     "read": info.get("bytes"), "sec": round(sec, 1), "ids": ids,
                     "err": err, "entries": info.get("entries")})
        print("%-9s %-30s %6.1fMB 读 %5.2fMB %5.1fs %s %s"
              % (src, title[:30], size / 1048576.0,
                 (info.get("bytes") or 0) / 1048576.0, sec, ids, err or ""), flush=True)
    json.dump(rows, open(os.path.join(DATA, "range_report.json"), "w"), ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
