#!/usr/bin/env python3
"""CurseForge 探针：从本地附件读 key，仅打印状态，不打印密钥内容。

密钥只在进程内存里存在，不落盘、不写日志、不输出。
用法: python3 cf_probe.py /path/to/attachment
"""
import json
import re
import sys
import urllib.error
import urllib.request

KEY_RE = re.compile(rb"\$2[aby]\$\d{2}\$[./A-Za-z0-9]{40,}")


def load_key(path):
    raw = open(path, "rb").read()
    raw = raw.replace(b"\xef\xbb\xbf", b"").strip()
    m = KEY_RE.search(raw)
    if m:
        return m.group(0).decode("ascii"), raw
    # 退化为取最长的不含空白的行
    lines = [l.strip() for l in raw.splitlines() if l.strip()]
    if not lines:
        return None, raw
    cand = max(lines, key=len)
    try:
        return cand.decode("ascii").strip("\"'"), raw
    except UnicodeDecodeError:
        return None, raw


def main():
    path = sys.argv[1]
    key, raw = load_key(path)
    print("file_bytes=%d lines=%d" % (len(raw), raw.count(b"\n") + 1))
    if not key:
        print("NO_KEY_FOUND")
        return 2
    print("key_shape_ok=%s key_len=%d" % (bool(KEY_RE.fullmatch(key.encode())), len(key)))

    url = "https://api.curseforge.com/v1/mods/search?gameId=432&searchFilter=sodium&pageSize=3"
    req = urllib.request.Request(url, headers={
        "x-api-key": key,
        "Accept": "application/json",
        "User-Agent": "modmatch/0.1",
    })
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            body = json.loads(r.read().decode("utf-8"))
        data = body.get("data") or []
        print("HTTP 200 | key VALID | hits=%d" % len(data))
        for d in data:
            print("  - %s | id=%s | slug=%s" % (d.get("name"), d.get("id"), d.get("slug")))
        return 0
    except urllib.error.HTTPError as e:
        print("HTTP %s | key rejected" % e.code)
        return 1
    except Exception as e:
        print("ERROR %s" % type(e).__name__)
        return 1


if __name__ == "__main__":
    sys.exit(main())
