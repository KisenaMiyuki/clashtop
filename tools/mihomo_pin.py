#!/usr/bin/env python3
"""Reads and updates packaging/mihomo.toml, the mihomo build clashtop ships.

Usage:
  python3 tools/mihomo_pin.py version            print the pinned tag (v1.19.34)
  python3 tools/mihomo_pin.py get TARGET         print "<asset> <sha256> <url>" for x86_64-linux, aarch64-linux
  python3 tools/mihomo_pin.py bump               pin upstream's latest release; prints the new tag,
                                                 or nothing when the pin is already the latest

`bump` reads GitHub's API (set GITHUB_TOKEN to avoid its rate limit) and takes
each file's SHA-256 from the release's asset digest, downloading the file to
hash it only when GitHub has none. Needs Python 3.11+ (tomllib).
"""
import hashlib
import json
import os
import re
import sys
import tomllib
import urllib.request
from pathlib import Path

PIN = Path(__file__).resolve().parent.parent / "packaging" / "mihomo.toml"
UPSTREAM = "MetaCubeX/mihomo"


def load():
    return tomllib.loads(PIN.read_text(encoding="utf-8"))


def asset_name(pattern, version):
    return pattern.replace("{version}", version)


def url_for(version, asset):
    return f"https://github.com/{UPSTREAM}/releases/download/{version}/{asset}"


def request(url):
    req = urllib.request.Request(url, headers={"User-Agent": "clashtop-ci"})
    token = os.environ.get("GITHUB_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        req.add_header("Authorization", f"Bearer {token}")
        req.add_header("Accept", "application/vnd.github+json")
    return urllib.request.urlopen(req, timeout=120)


def bump():
    pin = load()
    rel = json.load(request(f"https://api.github.com/repos/{UPSTREAM}/releases/latest"))
    tag = rel["tag_name"]
    if tag == pin["version"]:
        return
    assets = {a["name"]: a for a in rel["assets"]}
    text = PIN.read_text(encoding="utf-8")
    for target, t in pin["targets"].items():
        name = asset_name(t["asset"], tag)
        a = assets.get(name)
        if a is None:
            sys.exit(f"{target}: {name} is not in {UPSTREAM} {tag}")
        digest = (a.get("digest") or "").removeprefix("sha256:")
        if not digest:
            digest = hashlib.sha256(request(a["browser_download_url"]).read()).hexdigest()
        old = t["sha256"]
        if text.count(old) != 1:
            sys.exit(f"{target}: can't find its sha256 in {PIN}")
        text = text.replace(old, digest)
    text = re.sub(r'^version = ".*"$', f'version = "{tag}"', text, count=1, flags=re.M)
    PIN.write_text(text, encoding="utf-8")
    print(tag)


def main():
    args = sys.argv[1:]
    if args == ["version"]:
        print(load()["version"])
    elif len(args) == 2 and args[0] == "get":
        pin = load()
        t = pin["targets"].get(args[1])
        if t is None:
            sys.exit(f"no mihomo pinned for {args[1]}")
        name = asset_name(t["asset"], pin["version"])
        print(name, t["sha256"], url_for(pin["version"], name))
    elif args == ["bump"]:
        bump()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
