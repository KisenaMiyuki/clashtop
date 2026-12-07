//! Interface text through Fluent. Every language file is built into the
//! binary; lookups fall back along the language's chain and finally to
//! English, then to the message id itself.

use std::sync::RwLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

const FILES: [(&str, &str); 6] = [
    ("en", include_str!("../locales/en/main.ftl")),
    ("zh-Hans", include_str!("../locales/zh-Hans/main.ftl")),
    ("zh-Hant", include_str!("../locales/zh-Hant/main.ftl")),
    ("lzh", include_str!("../locales/lzh/main.ftl")),
    ("zh-x-meow", include_str!("../locales/zh-x-meow/main.ftl")),
    ("ja", include_str!("../locales/ja/main.ftl")),
];

struct Catalog {
    lang: String,
    chain: Vec<FluentBundle<FluentResource>>,
}

static CATALOG: RwLock<Option<Catalog>> = RwLock::new(None);

fn bundle(tag: &str) -> Option<FluentBundle<FluentResource>> {
    let src = FILES.iter().find(|(t, _)| *t == tag)?.1;
    // plural and number rules don't accept the private-use tag, so meow is formatted as zh-Hans
    let locale: LanguageIdentifier = if tag == "zh-x-meow" { "zh-Hans" } else { tag }
        .parse()
        .ok()?;
    let mut b = FluentBundle::new_concurrent(vec![locale]);
    // no bidi isolation marks: they would take cells in the terminal grid
    b.set_use_isolating(false);
    let res = FluentResource::try_new(src.to_string()).unwrap_or_else(|(r, _)| r);
    let _ = b.add_resource(res);
    Some(b)
}

fn chain_for(lang: &str) -> Vec<&'static str> {
    match lang {
        "zh-x-meow" => vec!["zh-x-meow", "zh-Hans", "en"],
        "en" => vec!["en"],
        l => FILES
            .iter()
            .find(|(t, _)| *t == l)
            .map(|(t, _)| vec![*t, "en"])
            .unwrap_or_else(|| vec!["en"]),
    }
}

/// Switches the interface language at once.
pub fn set_language(lang: &str) {
    let chain = chain_for(lang).into_iter().filter_map(bundle).collect();
    if let Ok(mut c) = CATALOG.write() {
        *c = Some(Catalog {
            lang: lang.to_string(),
            chain,
        });
    }
}

pub fn language() -> String {
    CATALOG
        .read()
        .ok()
        .and_then(|c| c.as_ref().map(|c| c.lang.clone()))
        .unwrap_or_else(|| "en".into())
}

fn format(id: &str, args: Option<&FluentArgs>) -> Option<String> {
    let guard = CATALOG.read().ok()?;
    let cat = guard.as_ref()?;
    for b in &cat.chain {
        if let Some(msg) = b.get_message(id) {
            if let Some(p) = msg.value() {
                let mut errs = vec![];
                return Some(b.format_pattern(p, args, &mut errs).into_owned());
            }
        }
    }
    None
}

/// The message for `id`; the id itself when no file has it.
pub fn t(id: &str) -> String {
    format(id, None).unwrap_or_else(|| id.to_string())
}

/// Labels marked `=…` are shown as written; others are message ids.
pub fn label(l: &str) -> String {
    match l.strip_prefix('=') {
        Some(raw) => raw.to_string(),
        None => t(l),
    }
}

/// Argument value for [`tf`].
pub enum A<'a> {
    S(&'a str),
    N(f64),
}

impl<'a> From<&'a str> for A<'a> {
    fn from(s: &'a str) -> Self {
        A::S(s)
    }
}
impl<'a> From<&'a String> for A<'a> {
    fn from(s: &'a String) -> Self {
        A::S(s.as_str())
    }
}
impl From<usize> for A<'_> {
    fn from(n: usize) -> Self {
        A::N(n as f64)
    }
}
impl From<u64> for A<'_> {
    fn from(n: u64) -> Self {
        A::N(n as f64)
    }
}
impl From<i64> for A<'_> {
    fn from(n: i64) -> Self {
        A::N(n as f64)
    }
}

/// The message for `id` with named variables.
pub fn tf(id: &str, vars: &[(&str, A)]) -> String {
    let mut args = FluentArgs::new();
    for (k, v) in vars {
        match v {
            A::S(s) => args.set(*k, FluentValue::from(s.to_string())),
            A::N(n) => args.set(*k, FluentValue::from(*n)),
        }
    }
    format(id, Some(&args)).unwrap_or_else(|| {
        let list: Vec<String> = vars
            .iter()
            .map(|(k, v)| match v {
                A::S(s) => format!("{k}={s}"),
                A::N(n) => format!("{k}={n}"),
            })
            .collect();
        format!("{id} {}", list.join(" "))
    })
}

/// Every message id English defines, for tests.
#[cfg(test)]
pub fn english_ids() -> Vec<String> {
    FILES[0]
        .1
        .lines()
        .filter_map(|l| {
            let (id, _) = l.split_once(" =")?;
            (id.chars().next()?.is_ascii_lowercase()
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            .then(|| id.to_string())
        })
        .collect()
}

/// Tests that switch the language hold this, since the catalog is global.
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_and_fallback() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_language("en");
        assert_eq!(t("dashboard"), "dashboard");
        assert_eq!(t("no-such-id"), "no-such-id");
        set_language("zh-Hans");
        assert_ne!(t("dashboard"), "dashboard");
        set_language("zh-x-meow");
        assert_ne!(t("dashboard"), "dashboard");
        set_language("en");
        assert!(english_ids().len() > 500);
    }
}
