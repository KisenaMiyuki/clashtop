# clashtop translations

Fluent (`.ftl`) files, one folder per language. English is the source: every other file must define the same message ids with the same variables.

```
locales/
  en/main.ftl          English, the source of truth
  zh-Hans/main.ftl     简体中文
  zh-Hant/main.ftl     繁體中文
  lzh/main.ftl         文言 (Classical Chinese)
  zh-x-meow/main.ftl   喵喵中文, a complete hand-written language of its own
  ja/main.ftl          日本語
```

The checker is `tools/check_locales.py`.

## Editing a translation

Find the message id in the English file, then change the same id in your language's file. Ids never change when the English wording changes, so editing English text doesn't break translations.

```ftl
rule-not-saved = Rule not saved
connections-closed = { $count ->
    [one] closed 1 connection
   *[other] closed { $count } connections
}
```

- **Variables** (`{ $count }`, `{ $profile }`) must keep their names. You can move them anywhere in the sentence, or drop the English plural branches if your language doesn't need them.
- **"translated" variables:** a comment like `# $mode: translated` means the app passes that value already translated (a mode name, a setting name, a label). Don't translate it again.
- **Braces** in text must be written as `{"{"}` and `{"}"}`.

## Adding a language

1. Copy `locales/en/main.ftl` to `locales/<tag>/main.ftl`, where `<tag>` is a BCP 47 language tag (`ko`, `fr`, `pt-BR`).
2. Translate the values. Leave the ids, comments and `{ $variables }` as they are.
3. Run `python3 tools/check_locales.py` (needs `pip install fluent.syntax`). It lists anything missing, extra, or with different variables.
4. Add the language to the `language` setting's values in clashtop, listed by its own name (e.g. 한국어).

## Rules every language follows

- **Never translate** log lines, rule types (DOMAIN-SUFFIX…), node, group and profile names, TOML keys, file contents, commands or API paths. They come from mihomo, the subscription or a file, and users search for them as written.
- **Width:** the terminal draws CJK characters two cells wide. Labels in fixed columns (key/value labels, table headers, key hints) should be short; longer ones are cut with `…`.
- **No missing ids:** clashtop shows English for a missing id, and the checker fails CI.

## 喵喵中文 (zh-x-meow)

A separate, complete file written by hand, not generated from 简体中文. Its vocabulary: 鱼罐头 subscription (a can of 小鱼干), 小鱼干 proxy, 鱼干盘 proxy group, 毛线团 connections, 猫主子 core, 猫规矩 rules, 猫日记 logs, 猫抓板 dashboard. 喵 is written in by hand where it reads as a sentence-final particle, never after nouns or labels.

Two runtime details:

- **Bundle locale:** `zh-x-meow` is a private-use tag, which plural and number-format libraries don't know (Python's Babel rejects it, and Rust's `unic-langid` doesn't parse `-x-` extensions). The app keeps `zh-x-meow` as the language name and folder, but creates its Fluent bundle with the locale `zh-Hans`.
- **Fallback chain:** zh-x-meow → zh-Hans → en.
