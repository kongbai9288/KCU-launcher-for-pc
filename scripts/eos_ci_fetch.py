"""CI-only: fetch owner-controlled EOS material into the runner temp dir.

No credential values are stored in this repository. The token comes from the
`secrets.EOS` environment secret and is only read from the process environment.
"""
import base64
import json
import os
import stat
import sys
import urllib.error
import urllib.request

API = "https://api.github.com"
REPO = os.environ.get("EOS_REPO", "kongbai9288/eos")
DEST = os.environ.get("EOS_DEST") or os.path.join(
    os.environ.get("RUNNER_TEMP", "/tmp"), "kcu-eos"
)
TARGETS = ("eos.properties",)


def get(path, token):
    req = urllib.request.Request(
        API + path,
        headers={
            "User-Agent": "KCU-CI/1",
            "Accept": "application/vnd.github+json",
            "Authorization": "Bearer " + token,
        },
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        return resp.status, json.loads(resp.read() or b"{}")


def main():
    token = os.environ.get("EOS_TOKEN", "")
    if not token:
        print("EOS_TOKEN=absent")
        return 0
    try:
        status, tree = get("/repos/" + REPO + "/git/trees/main?recursive=1", token)
    except urllib.error.HTTPError as exc:
        print("EOS_TREE=unavailable http=" + str(exc.code))
        return 0
    except urllib.error.URLError:
        print("EOS_TREE=unreachable")
        return 0
    if status != 200:
        print("EOS_TREE=unavailable http=" + str(status))
        return 0
    blobs = [
        x for x in tree.get("tree", [])
        if x.get("type") == "blob" and x.get("path") in TARGETS
    ]
    os.makedirs(DEST, exist_ok=True)
    written = 0
    for item in blobs:
        try:
            st, blob = get("/repos/" + REPO + "/git/blobs/" + item["sha"], token)
        except (urllib.error.HTTPError, urllib.error.URLError):
            continue
        if st != 200 or blob.get("encoding") != "base64":
            continue
        out = os.path.join(DEST, os.path.basename(item["path"]))
        with open(out, "wb") as fh:
            fh.write(base64.b64decode(blob.get("content", "")))
        os.chmod(out, stat.S_IRUSR | stat.S_IWUSR)
        written += 1
    print("EOS_FILES=" + str(written) + " EOS_TREE_TRUNCATED=" + str(bool(tree.get("truncated"))))
    github_env = os.environ.get("GITHUB_ENV")
    if github_env and written:
        with open(github_env, "a", encoding="utf-8") as fh:
            fh.write("KCU_EOS_DIR=" + DEST + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
