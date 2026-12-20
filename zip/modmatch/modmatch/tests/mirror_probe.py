#!/usr/bin/env python3
"""下载源体检：BMCLAPI 到底覆不覆盖 CurseForge（文档 + 实测）。"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from modmatch import mirror, sources as S


def head(url, rng=True):
    try:
        t0 = time.time()
        hdr = {"User-Agent": S.UA}
        if rng:
            hdr["Range"] = "bytes=0-64"
        req = __import__("urllib.request", fromlist=["Request"]).Request(url, headers=hdr)
        with __import__("urllib.request", fromlist=["urlopen"]).urlopen(req, timeout=25) as r:
            return r.status, len(r.read()), int((time.time() - t0) * 1000)
    except Exception as e:
        return getattr(e, "code", "ERR:%s" % type(e).__name__), 0, 0


def main():
    print("当前链路：", [c[0] for c in mirror.chain()])
    cases = [
        ("BMCLAPI 版本清单（官方支持的资源）",
         "https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json"),
        ("BMCLAPI CurseForge 文件路径（疑似支持）",
         "https://bmclapi2.bangbang93.com/files/8907/966/argus-fabric-mc26.3-0.9.1.jar"),
        ("BMCLAPI CurseForge API 代理（疑似支持）",
         "https://bmclapi2.bangbang93.com/curseforge/v1/mods/1575740"),
        ("CurseForge 官方 CDN 直链（无签名）",
         "https://mediafilez.forgecdn.net/files/8907/966/argus-fabric-mc26.3-0.9.1.jar"),
    ]
    rows = []
    for name, u in cases:
        st, n, ms = head(u)
        print("  %-42s %s  %6s字节  %5sms" % (name, st, n, ms))
        rows.append({"case": name, "url": u, "status": st, "bytes": n, "ms": ms})
    ok_bmcl = any(r["status"] in (200, 206) and "version_manifest" in r["url"] for r in rows)
    cf_ok = any(r["status"] in (200, 206) and "/files/" in r["url"] for r in rows)
    print("\n结论：BMCLAPI 在线 = %s；BMCLAPI 覆盖 CurseForge 文件 = %s" % (ok_bmcl, cf_ok))
    if not cf_ok:
        print("      （官方文档 https://bmclapidoc.bangbang93.com/ 的接口清单里也没有任何 curseforge 路径）")
    json.dump({"rows": rows, "bmclapi_online": ok_bmcl, "bmclapi_covers_cf": cf_ok},
              open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..",
                                "data", "mirror_probe.json"), "w"), ensure_ascii=False, indent=1)
    print("明细已存 data/mirror_probe.json")


if __name__ == "__main__":
    main()
