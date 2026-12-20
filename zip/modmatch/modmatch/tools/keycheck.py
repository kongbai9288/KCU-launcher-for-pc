#!/usr/bin/env python3
"""校验 CurseForge API Key 是否可用。

密钥只从文件读取，永不打印、永不写入 stdout/日志。
只输出 HTTP 状态码和命中数量。
"""
import sys
import os
import json
import urllib.request
import urllib.error

DEFAULT = os.path.expanduser("~/.config/modmatch/curseforge.key")


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else DEFAULT
    if not os.path.exists(path):
        print("KEYFILE_MISSING")
        return 2
    with open(path, "r") as f:
        key = f.read().strip()
    if len(key) < 8:
        print("KEYFILE_INVALID")
        return 2

    url = "https://api.curseforge.com/v1/mods/search?gameId=432&searchFilter=sodium&pageSize=3"
    req = urllib.request.Request(url, headers={
        "x-api-key": key,
        "Accept": "application/json",
        "User-Agent": "modmatch-keycheck/1.0",
    })
    try:
        with urllib.request.urlopen(req, timeout=25) as r:
            body = json.loads(r.read().decode("utf-8"))
        data = body.get("data") or []
        titles = [d.get("name") for d in data]
        print("HTTP 200 | key OK | %d hits | %s" % (len(data), " / ".join(t for t in titles if t)))
        return 0
    except urllib.error.HTTPError as e:
        print("HTTP %s | key rejected or blocked" % e.code)
        return 1
    except Exception as e:
        print("ERROR %s" % type(e).__name__)
        return 1


if __name__ == "__main__":
    sys.exit(main())
