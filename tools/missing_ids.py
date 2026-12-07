#!/usr/bin/env python3
"""Lists message ids the Rust code uses that locales/en/main.ftl doesn't define."""
import re, sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
en = set(re.findall(r"^([a-z][a-z0-9-]*) =", (root / "locales/en/main.ftl").read_text(), re.M))
pats = [
    r'\bt\("([^"]+)"\)', r'\btf\("([^"]+)"', r'\bkey\(g, "[^"]*", "([^"]+)"\)', r'\bkv\("([^"]+)"',
    r'label\("([a-z][^"=]*)"', r'name: "([^"]+)"', r'desc: "([^"]+)"', r'\("[^"]*", "([a-z][a-z0-9-]+)"\)',
    r'"(mode-desc-[a-z]+|help-[a-z-]+)"', r'=> "([a-z][a-z0-9-]+)",\s*$', r'lab\("([^"]+)"',
]
used = {}
for f in sorted((root / "src").rglob("*.rs")):
    text = f.read_text()
    for p in pats:
        for m in re.finditer(p, text, re.M):
            used.setdefault(m.group(1), f.relative_to(root))
# t(if a { "x" } else { "y" }) and similar
for f in sorted((root / "src").rglob("*.rs")):
    for m in re.finditer(r'\bt\(if [^{]+\{ "([^"]+)" \} else \{ "([^"]+)" \}\)', f.read_text()):
        for g in m.groups():
            used.setdefault(g, f.relative_to(root))
skip = {"=", "", "a", "false", "no-such-id", "default", "gruvbox-dark", "nord", "tokyo-night", "daylight",
        # process names in src/others.rs
        "mihomo", "clash-rs"}
missing = sorted(k for k in used if k not in en and not k.startswith("=") and k not in skip and re.fullmatch(r"[a-z][a-z0-9-]*", k))
for k in missing:
    print(f"{k}\t{used[k]}")
sys.exit(1 if missing else 0)
