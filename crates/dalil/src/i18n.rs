//! Internationalization: catalog loading, locale negotiation and translation helpers.
//!
//! The catalogs live at the repository root in `locales/` and are compiled into the
//! binary by `rust-i18n` (see `docs/i18n.md`). English is the app default
//! (Mohamed's rule, 2026-12-29); Arabic ships with full RTL layout via Rune
//! `Direction::Rtl` and Spanish ships too.
//!
//! - [`init`] picks the initial locale: `DALIL_LANG` > the configured setting >
//!   the system locale > English.
//! - [`set_language`] switches the language at runtime, without a restart.
//! - [`t`] translates a key; [`t_args`] also fills `{{placeholders}}`.
//! - [`plural`] resolves the CLDR `one`/`other` variant of a plural message.

use std::fmt::Write as _;

rust_i18n::i18n!("../../locales", fallback = "en");

/// Every locale shipped in v1, in menu order (the catalog tests iterate it; a
/// language menu will consume it once one exists).
#[cfg(test)]
pub const SUPPORTED_LOCALES: [Locale; 3] = [Locale::Ar, Locale::En, Locale::Es];

/// English is the app default and the catalog fallback.
pub const DEFAULT_LOCALE: Locale = Locale::En;

/// Developer override for the active language (wins over the config file).
pub const LANGUAGE_ENV: &str = "DALIL_LANG";

/// A language shipped in v1. Tags are BCP 47; region variants are out of scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Locale {
    /// Arabic (RTL).
    Ar,
    /// English, the source language and the default.
    #[default]
    En,
    /// Spanish.
    Es,
}

impl Locale {
    /// The BCP 47 tag used by the catalogs (`en`, `es`).
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Ar => "ar",
            Self::En => "en",
            Self::Es => "es",
        }
    }

    /// Parse a tag (`es`, `es-ES`, `es_ES`) to a shipped locale.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let language = tag
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match language.as_str() {
            "ar" => Some(Self::Ar),
            "en" => Some(Self::En),
            "es" => Some(Self::Es),
            _ => None,
        }
    }
}

/// The locale reported by the operating system, if it is one we ship.
#[allow(dead_code)]
pub fn system_locale() -> Option<Locale> {
    sys_locale::get_locale()
        .as_deref()
        .and_then(Locale::from_tag)
}

/// The locale forced through `DALIL_LANG`, if any.
pub fn env_locale() -> Option<Locale> {
    std::env::var(LANGUAGE_ENV)
        .ok()
        .and_then(|value| Locale::from_tag(&value))
}

/// Resolve the startup locale from the setting (`"system"`, `"en"`, `"es"` or unset).
pub fn negotiate(setting: Option<&str>) -> Locale {
    // English is the default; an explicit setting or DALIL_LANG wins, and a
    // saved language choice is kept.
    env_locale()
        .or_else(|| setting.and_then(Locale::from_tag))
        .unwrap_or(DEFAULT_LOCALE)
}

/// Negotiate and apply the startup locale; returns the one that was chosen.
pub fn init(setting: Option<&str>) -> Locale {
    let locale = negotiate(setting);
    set_language(locale);
    locale
}

impl Locale {
    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Ar)
    }
}

/// Switch the active language. Open windows re-render with the new catalog.
/// Rune mirrors rows/alignment/overlays under `Direction::Rtl` (applied at
/// the shell root); `labels::set_direction` covers kit chrome (menus,
/// tooltips, window controls). File names and paths stay LTR islands via
/// bidi shaping.
pub fn set_language(locale: Locale) {
    rust_i18n::set_locale(locale.tag());
    rune::labels::set_direction(if locale.is_rtl() {
        rune::Direction::Rtl
    } else {
        rune::Direction::Ltr
    });
}

/// The active language.
pub fn current() -> Locale {
    Locale::from_tag(&rust_i18n::locale()).unwrap_or(DEFAULT_LOCALE)
}

/// Translate a key in the active locale (English fallback, then the key itself).
pub fn t(key: &str) -> String {
    _rust_i18n_translate(&rust_i18n::locale(), key).into_owned()
}

/// Translate a key and replace `{{name}}` placeholders with the given values.
///
/// Values are inserted verbatim; paths are quoted by the message itself.
pub fn t_args(key: &str, args: &[(&str, String)]) -> String {
    let mut text = t(key);
    for (name, value) in args {
        let mut placeholder = String::new();
        let _ = write!(placeholder, "{{{{{name}}}}}");
        text = text.replace(&placeholder, value);
    }
    text
}

/// CLDR plural category. Arabic has six (zero/one/two/few/many/other);
/// catalogs may provide the extra Arabic keys, otherwise `plural` falls
/// back to the `one`/`other` pair every catalog carries.
pub fn plural_category(count: u64) -> &'static str {
    if current() == Locale::Ar {
        return arabic_plural_category(count);
    }
    if count == 1 { "one" } else { "other" }
}

pub fn arabic_plural_category(count: u64) -> &'static str {
    match count {
        0 => "zero",
        1 => "one",
        2 => "two",
        n if (3..=10).contains(&(n % 100)) => "few",
        n if (11..=99).contains(&(n % 100)) => "many",
        _ => "other",
    }
}

/// The catalog key for a plural message, e.g. `view.status.items` + 2 -> `...items.other`.
pub fn plural_key(key: &str, count: u64) -> String {
    format!("{key}.{}", plural_category(count))
}

/// Translate a plural message and fill `{{count}}`.
pub fn plural(key: &str, count: u64) -> String {
    let exact = plural_key(key, count);
    let resolved = if t(&exact).ends_with(&exact) {
        // Arabic category key missing: fall back to one/other.
        format!("{key}.{}", if count == 1 { "one" } else { "other" })
    } else {
        exact
    };
    t_args(&resolved, &[("count", count.to_string())])
}

/// Display a size given in bytes (IEC units, one decimal for non-integer values).
///
/// Unit symbols are not translated; the decimal separator comes from the catalog
/// string when it is embedded, `human_bytes` keeps it locale-neutral in v1.
pub fn size(bytes: u64) -> String {
    human_bytes::human_bytes(bytes as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    const EN_CATALOG: &str = include_str!("../../../locales/en.json");
    const ES_CATALOG: &str = include_str!("../../../locales/es.json");
    const AR_CATALOG: &str = include_str!("../../../locales/ar.json");

    fn catalog(source: &str) -> BTreeMap<String, String> {
        let value: serde_json::Value =
            serde_json::from_str(source).expect("the catalog is valid JSON");
        let object = value
            .as_object()
            .expect("the catalog is a flat JSON object");
        object
            .iter()
            .map(|(key, value)| {
                let text = value.as_str().expect("every catalog value is a string");
                (key.clone(), text.to_owned())
            })
            .collect()
    }

    fn placeholders(message: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut rest = message;
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else { break };
            found.insert(after[..end].to_owned());
            rest = &after[end + 2..];
        }
        found
    }

    #[test]
    fn catalogs_have_key_and_placeholder_parity() {
        let en = catalog(EN_CATALOG);
        let es = catalog(ES_CATALOG);
        let en_keys: BTreeSet<&String> = en.keys().collect();
        let es_keys: BTreeSet<&String> = es.keys().collect();
        assert_eq!(
            en_keys, es_keys,
            "en.json and es.json must contain the same keys"
        );
        let ar = catalog(AR_CATALOG);
        assert_eq!(
            en_keys,
            ar.keys().collect::<BTreeSet<&String>>(),
            "ar.json must contain the same keys as en.json"
        );
        for (key, english) in &en {
            assert_eq!(
                placeholders(english),
                placeholders(&ar[key]),
                "placeholder mismatch for {key} in ar.json"
            );
            assert!(!ar[key].trim().is_empty(), "empty ar value for {key}");
        }
        assert!(
            ar.values()
                .filter(|v| v.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)))
                .count()
                * 100
                / ar.len()
                >= 70,
            "at least 70% of Arabic catalog values contain Arabic script"
        );
        assert_eq!(
            en.len(),
            1066,
            "the catalogs include KDE Connect, throw, folder size, drag count, group-by-kind, search category, clean, duplicates, bookmark, custom sidebar, sidebar customization, tags, recents, conflict option, multi-pane layout, command bar, photos and columns views, color theme, window opacity, drawer, updates, undo history, journal recovery, phase B3 hard/platform (connect/drive/picker/console/default manager) and symlink/other-pane keys"
        );

        for (key, english) in &en {
            let spanish = &es[key];
            assert_eq!(
                placeholders(english),
                placeholders(spanish),
                "placeholder mismatch for {key}"
            );
            for (catalog, message) in [("en", english), ("es", spanish)] {
                assert!(
                    !message.trim().is_empty(),
                    "empty value for {key} in {catalog}.json"
                );
                assert_eq!(
                    message.as_str(),
                    message.trim(),
                    "value for {key} in {catalog}.json has surrounding whitespace"
                );
            }
            if let Some(base) = key.strip_suffix(".one") {
                assert!(
                    en.contains_key(&format!("{base}.other")),
                    "missing .other for {key}"
                );
            }
        }
    }

    #[test]
    fn throw_action_and_exit_hint_are_localized() {
        let en = catalog(EN_CATALOG);
        let es = catalog(ES_CATALOG);
        assert_eq!(en["ops.throw_to_trash"], "Throw to Trash");
        assert_eq!(es["ops.throw_to_trash"], "Lanzar a la papelera");
        assert_eq!(en["throw.title"], "Throw to Trash");
        assert_eq!(es["throw.title"], "Lanzar a la papelera");
        assert_eq!(en["throw.exit"], "Exit");
        assert_eq!(es["throw.exit"], "Salir");
        assert_eq!(en["throw.exit_hint"], "Press Esc to exit");
        assert_eq!(es["throw.exit_hint"], "Pulsa Esc para salir");
    }

    #[test]
    fn every_chrome_key_exists_in_both_catalogs() {
        // The shell, sidebar, toolbar, breadcrumbs, tabs and status bar must never
        // render a raw key: this is the list they ask for.
        const CHROME_KEYS: &[&str] = &[
            "a11y.progress_running",
            "app.name",
            "app.settings",
            "app.shortcuts",
            "common.cancel",
            "common.close",
            "common.retry",
            "nav.back",
            "nav.forward",
            "nav.path.edit",
            "nav.reload",
            "nav.sidebar.devices",
            "nav.sidebar.favorites",
            "nav.sidebar.home",
            "nav.sidebar.network",
            "nav.sidebar.title",
            "nav.sidebar.toggle",
            "nav.sidebar.trash",
            "nav.up",
            "ops.copy",
            "ops.progress.cancel",
            "ops.progress.waiting",
            "panes.split",
            "preview.close",
            "preview.title",
            "search.clear",
            "search.open",
            "search.placeholder",
            "tabs.close",
            "tabs.new",
            "tabs.next",
            "tabs.previous",
            "tasks.empty",
            "tasks.open",
            "tasks.title",
            "view.column.modified",
            "view.column.name",
            "view.column.size",
            "view.empty",
            "view.mode.details",
            "view.mode.icons",
            "view.mode.list",
            "view.mode.menu",
        ];
        for locale in SUPPORTED_LOCALES {
            for key in CHROME_KEYS {
                let text = _rust_i18n_translate(locale.tag(), key);
                assert_ne!(text, *key, "{key} is missing from {}.json", locale.tag());
                assert!(
                    !text.trim().is_empty(),
                    "{key} is blank in {}",
                    locale.tag()
                );
            }
        }
    }

    #[test]
    fn catalogs_are_compiled_into_the_binary() {
        assert_eq!(_rust_i18n_translate("en", "app.name"), "Dalil");
        assert_eq!(_rust_i18n_translate("en", "common.cancel"), "Cancel");
        assert_eq!(_rust_i18n_translate("es", "common.cancel"), "Cancelar");
    }

    #[test]
    fn locale_tags_round_trip() {
        for locale in SUPPORTED_LOCALES {
            assert_eq!(Locale::from_tag(locale.tag()), Some(locale));
        }
        assert_eq!(Locale::from_tag("es-ES"), Some(Locale::Es));
        assert_eq!(Locale::from_tag("en_US"), Some(Locale::En));
        assert_eq!(Locale::from_tag("fr"), None);
        assert_eq!(Locale::from_tag("ar-EG"), Some(Locale::Ar));
        assert!(Locale::Ar.is_rtl());
        assert_eq!(Locale::default(), DEFAULT_LOCALE);
        assert_eq!(DEFAULT_LOCALE, Locale::En, "English is the default");
    }

    #[test]
    fn plural_categories_follow_cldr_en_es() {
        assert_eq!(arabic_plural_category(0), "zero");
        assert_eq!(arabic_plural_category(2), "two");
        assert_eq!(arabic_plural_category(5), "few");
        assert_eq!(arabic_plural_category(23), "many");
        assert_eq!(arabic_plural_category(100), "other");
        set_language(Locale::En);
        assert_eq!(plural_category(1), "one");
        assert_eq!(plural_category(0), "other");
        assert_eq!(plural_category(2), "other");
        assert_eq!(plural_key("view.status.items", 1), "view.status.items.one");
        assert_eq!(
            plural_key("view.status.items", 5),
            "view.status.items.other"
        );
    }
}
