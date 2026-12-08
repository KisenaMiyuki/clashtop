#!/usr/bin/env python3
"""Draft release notes from the scoped commit subjects since the previous tag.

Usage: python3 tools/release_notes.py TAG

Commits are grouped by scope (`core: ...`, `ui: ...`); subjects without one go
under "other". Edit the published notes by hand where needed, and always say
there when settings.toml, profiles.json or the config layers changed.
"""
import subprocess
import sys
import tomllib
from collections import OrderedDict
from pathlib import Path

root = Path(__file__).resolve().parent.parent


def git(*args):
    return subprocess.run(["git", *args], cwd=root, capture_output=True, text=True)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    tag = sys.argv[1]
    prev = git("describe", "--tags", "--abbrev=0", f"{tag}^")
    rng = f"{prev.stdout.strip()}..{tag}" if prev.returncode == 0 else tag
    log = git("log", "--no-merges", "--format=%s", rng)
    if log.returncode != 0:
        sys.exit(log.stderr)
    groups = OrderedDict()
    for subject in log.stdout.splitlines():
        scope, sep, rest = subject.partition(": ")
        if not sep or " " in scope:
            scope, rest = "other", subject
        groups.setdefault(scope, []).append(rest)
    pin = tomllib.loads((root / "packaging" / "mihomo.toml").read_text(encoding="utf-8"))
    mihomo = pin["version"]
    out = [
        f"Bundled core: mihomo {mihomo} "
        f"([upstream release](https://github.com/MetaCubeX/mihomo/releases/tag/{mihomo})).",
        "",
        "Download the archive for your machine, extract it and run `clashtop`; mihomo is the "
        "file beside it. An installed clashtop updates itself from settings (`o`) or with "
        "`clashtop update`.",
        "",
    ]
    for scope in sorted(groups, key=lambda s: (s == "other", s)):
        out.append(f"### {scope}")
        out += [f"- {s}" for s in groups[scope]]
        out.append("")
    out += [
        "---",
        f"mihomo is GPL-3.0. Its source for {mihomo} is attached as "
        f"`mihomo-{mihomo}-source.tar.gz` and `mihomo-{mihomo}-vendor.tar.gz`.",
    ]
    print("\n".join(out))


if __name__ == "__main__":
    main()
