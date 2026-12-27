//! Extensible multi-locale string registry with English fallback.

use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Translator {
    active_locale: String,
    bundles: HashMap<String, HashMap<String, String>>,
}

impl Translator {
    pub fn new(locale: impl Into<String>) -> Self {
        let mut t = Self {
            active_locale: locale.into(),
            bundles: HashMap::new(),
        };
        t.register_bundle(
            "en",
            [
                ("bar.start", "Start"),
                ("bar.search", "Search"),
                ("bar.weather", "Weather"),
                ("taskmgr.title", "Task Manager"),
                ("taskmgr.protected", "Critical Windows process"),
                ("explorer.title", "File Explorer"),
            ],
        );
        t
    }

    pub fn active_locale(&self) -> &str {
        &self.active_locale
    }

    pub fn set_locale(&mut self, locale: impl Into<String>) {
        self.active_locale = locale.into();
    }

    pub fn register_bundle<I, K, V>(&mut self, locale: impl Into<String>, entries: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let map = self.bundles.entry(locale.into()).or_default();
        for (k, v) in entries {
            map.insert(k.into(), v.into());
        }
    }

    pub fn tr<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(val) = self.bundles.get(&self.active_locale).and_then(|b| b.get(key)) {
            return val.as_str();
        }
        if let Some(val) = self.bundles.get("en").and_then(|b| b.get(key)) {
            return val.as_str();
        }
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_active_locale_with_english_and_key_fallback() {
        let mut t = Translator::new("fr");
        t.register_bundle("fr", [("bar.search", "Rechercher")]);

        assert_eq!(t.tr("bar.search"), "Rechercher");
        assert_eq!(t.tr("bar.start"), "Start");
        assert_eq!(t.tr("unknown.key"), "unknown.key");
    }
}
