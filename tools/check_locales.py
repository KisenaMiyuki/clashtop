#!/usr/bin/env python3
"""Check clashtop's Fluent files against the English source.

Usage: python3 tools/check_locales.py [locales_dir]     (needs: pip install fluent.syntax)

For every language it reports parse errors, message ids missing from the file,
ids the English file doesn't have, ids defined twice in one file (Fluent keeps
only the first), and variables that differ from English.
Exits non-zero when anything is wrong, so it can run in CI.
"""
import sys
from pathlib import Path
from fluent.syntax import FluentParser, ast, visitor

class Vars(visitor.Visitor):
    def __init__(self): super().__init__(); self.names = set()
    def visit_VariableReference(self, node): self.names.add(node.id.name)

def load(path):
    res = FluentParser().parse(path.read_text(encoding='utf-8'))
    errors = [f'parse error near: {e.content[:60]!r}' for e in res.body if isinstance(e, ast.Junk)]
    msgs = {}
    for e in res.body:
        if isinstance(e, ast.Message):
            if e.id.name in msgs:
                errors.append(f'defined twice: {e.id.name}')
            v = Vars(); v.visit(e); msgs[e.id.name] = v.names
    return msgs, errors

def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "locales")
    en, en_err = load(root / 'en' / 'main.ftl')
    bad = bool(en_err)
    for j in en_err: print(f'en: {j}')
    for lang_dir in sorted(p for p in root.iterdir() if p.is_dir() and p.name != 'en'):
        msgs, errs = load(lang_dir / 'main.ftl')
        missing = sorted(set(en) - set(msgs)); extra = sorted(set(msgs) - set(en))
        var_diff = sorted(k for k in set(en) & set(msgs) if en[k] != msgs[k])
        status = 'ok' if not (errs or missing or extra or var_diff) else 'PROBLEMS'
        print(f'{lang_dir.name:10} {len(msgs):4} messages  {status}')
        for j in errs: print(f'  {j}')
        for k in missing: print(f'  missing: {k}')
        for k in extra: print(f'  not in en: {k}')
        for k in var_diff: print(f'  variables differ in {k}: en {sorted(en[k])}, here {sorted(msgs[k])}')
        bad |= status != 'ok'
    sys.exit(1 if bad else 0)

if __name__ == '__main__':
    main()
