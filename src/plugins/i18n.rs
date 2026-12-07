//! 102: plugin-provided localization.
//!
//! A plugin ships its own locale packs under keys prefixed with its id.
//! Resolution order: exact locale pack -> en-US pack -> host pack for the
//! locale -> host en-US pack -> the key itself. The key fallback is always
//! ASCII so a missing translation never produces a blank button.
use crate::plugins::util::{is_withheld, valid_id, valid_locale};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const DEFAULT_LOCALE: &str = "en-US";
pub const MAX_PACK_ENTRIES: usize = 256;
pub const MAX_KEY_BYTES: usize = 128;
pub const MAX_TEXT_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I18nResult {
    Ok,
    InvalidId,
    InvalidLocale,
    BadKey,
    Withheld,
    Duplicate,
    TooMany,
}

impl I18nResult {
    pub fn code(&self) -> &'static str {
        match self {
            I18nResult::Ok => "ok",
            I18nResult::InvalidId => "invalid_id",
            I18nResult::InvalidLocale => "invalid_locale",
            I18nResult::BadKey => "bad_key",
            I18nResult::Withheld => "withheld",
            I18nResult::Duplicate => "duplicate",
            I18nResult::TooMany => "too_many",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    pub locale: String,
    pub key: String,
    pub text: String,
    /// pack | pack_fallback | host | host_fallback | key
    pub source: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct PluginI18n {
    /// locale -> owner -> key -> text
    packs: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
    /// locale -> key -> text (host-provided, read-only to plugins)
    host: BTreeMap<String, BTreeMap<String, String>>,
}

impl PluginI18n {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_pack(
        &mut self,
        owner: &str,
        locale: &str,
        entries: &BTreeMap<String, String>,
    ) -> I18nResult {
        if !valid_id(owner) {
            return I18nResult::InvalidId;
        }
        if !valid_locale(locale) {
            return I18nResult::InvalidLocale;
        }
        if entries.len() > MAX_PACK_ENTRIES {
            return I18nResult::TooMany;
        }
        let prefix = format!("plugin.{}.", owner);
        for (k, v) in entries {
            if k.len() > MAX_KEY_BYTES || !k.starts_with(&prefix) || !k.is_ascii() {
                return I18nResult::BadKey;
            }
            if v.len() > MAX_TEXT_BYTES {
                return I18nResult::TooMany;
            }
            if is_withheld(k) {
                return I18nResult::Withheld;
            }
        }
        let by_locale = self.packs.entry(locale.to_string()).or_default();
        if by_locale.contains_key(owner) {
            return I18nResult::Duplicate;
        }
        by_locale.insert(owner.to_string(), entries.clone());
        I18nResult::Ok
    }

    pub fn remove_pack(&mut self, owner: &str, locale: &str) -> bool {
        let Some(by_locale) = self.packs.get_mut(locale) else {
            return false;
        };
        let ok = by_locale.remove(owner).is_some();
        if by_locale.is_empty() {
            self.packs.remove(locale);
        }
        ok
    }

    /// Host language packs are injected by the launcher (for example from
    /// demos/lang/*.js). Plugins cannot write into this map.
    pub fn load_host_entries(&mut self, locale: &str, entries: &BTreeMap<String, String>) -> I18nResult {
        if !valid_locale(locale) {
            return I18nResult::InvalidLocale;
        }
        if entries.len() > MAX_PACK_ENTRIES {
            return I18nResult::TooMany;
        }
        for (k, v) in entries {
            if k.len() > MAX_KEY_BYTES || k.is_empty() || v.len() > MAX_TEXT_BYTES {
                return I18nResult::BadKey;
            }
        }
        self.host.insert(locale.to_string(), entries.clone());
        I18nResult::Ok
    }

    pub fn translate(&self, locale: &str, key: &str) -> Translation {
        let mk = |text: String, source: &'static str| Translation {
            locale: locale.to_string(),
            key: key.to_string(),
            text,
            source,
        };
        if key.starts_with("plugin.") {
            let parts: Vec<&str> = key.split('.').collect();
            if parts.len() >= 3 {
                let owner = parts[1];
                if let Some(t) = self
                    .packs
                    .get(locale)
                    .and_then(|m| m.get(owner))
                    .and_then(|m| m.get(key))
                {
                    return mk(t.clone(), "pack");
                }
                if locale != DEFAULT_LOCALE {
                    if let Some(t) = self
                        .packs
                        .get(DEFAULT_LOCALE)
                        .and_then(|m| m.get(owner))
                        .and_then(|m| m.get(key))
                    {
                        return mk(t.clone(), "pack_fallback");
                    }
                }
            }
        }
        if let Some(t) = self.host.get(locale).and_then(|m| m.get(key)) {
            return mk(t.clone(), "host");
        }
        if locale != DEFAULT_LOCALE {
            if let Some(t) = self.host.get(DEFAULT_LOCALE).and_then(|m| m.get(key)) {
                return mk(t.clone(), "host_fallback");
            }
        }
        mk(key.to_string(), "key")
    }

    pub fn t(&self, locale: &str, key: &str) -> String {
        self.translate(locale, key).text
    }

    pub fn locales(&self) -> Vec<String> {
        let mut v: Vec<String> = self.packs.keys().chain(self.host.keys()).cloned().collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn pack_count(&self) -> usize {
        self.packs.values().map(|m| m.len()).sum()
    }

    pub fn unload(&mut self, owner: &str) {
        for by_locale in self.packs.values_mut() {
            by_locale.remove(owner);
        }
        self.packs.retain(|_, v| !v.is_empty());
    }

    pub fn snapshot(&self) -> Value {
        json!({
            "locales": self.locales(),
            "packs": self.pack_count(),
            "host_locales": self.host.keys().cloned().collect::<Vec<String>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(_owner: &str, pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn exact_locale_wins_then_en_us_then_key() {
        let mut i = PluginI18n::new();
        let zh = pack("alpha", &[("plugin.alpha.title", "标题")]);
        let en = pack("alpha", &[("plugin.alpha.title", "Title")]);
        assert_eq!(i.register_pack("alpha", "zh-CN", &zh), I18nResult::Ok);
        assert_eq!(i.register_pack("alpha", DEFAULT_LOCALE, &en), I18nResult::Ok);
        let a = i.translate("zh-CN", "plugin.alpha.title");
        assert_eq!(a.text, "标题");
        assert_eq!(a.source, "pack");
        let b = i.translate("fr-FR", "plugin.alpha.title");
        assert_eq!(b.text, "Title");
        assert_eq!(b.source, "pack_fallback");
        let c = i.translate("zh-CN", "plugin.beta.missing");
        assert_eq!(c.text, "plugin.beta.missing");
        assert_eq!(c.source, "key");
        assert!(c.text.is_ascii());
        assert_eq!(i.pack_count(), 2);
    }

    #[test]
    fn host_pack_is_a_fallback_before_the_bare_key() {
        let mut i = PluginI18n::new();
        let en = pack("host", &[("app.settings", "Settings")]);
        let zh = pack("host", &[("app.settings", "设置")]);
        assert_eq!(i.load_host_entries("zh-CN", &zh), I18nResult::Ok);
        assert_eq!(i.load_host_entries(DEFAULT_LOCALE, &en), I18nResult::Ok);
        assert_eq!(i.translate("zh-CN", "app.settings").text, "设置");
        assert_eq!(i.translate("zh-CN", "app.settings").source, "host");
        assert_eq!(i.translate("de-DE", "app.settings").text, "Settings");
        assert_eq!(i.translate("de-DE", "app.settings").source, "host_fallback");
        assert_eq!(i.locales(), vec!["en-US", "zh-CN"]);
    }

    #[test]
    fn keys_must_be_namespaced_to_their_owner() {
        let mut i = PluginI18n::new();
        assert_eq!(i.register_pack("alpha", "zh-CN", &pack("alpha", &[("plugin.beta.x", "X")])), I18nResult::BadKey);
        assert_eq!(i.register_pack("alpha", "zh-CN", &pack("alpha", &[("host.x", "X")])), I18nResult::BadKey);
        assert_eq!(i.register_pack("alpha", "中文", &pack("alpha", &[])), I18nResult::InvalidLocale);
        assert_eq!(i.register_pack("", "zh-CN", &pack("alpha", &[])), I18nResult::InvalidId);
        assert_eq!(i.register_pack("alpha", "zh-CN", &pack("alpha", &[("plugin.alpha.x", "X")])), I18nResult::Ok);
        assert_eq!(i.register_pack("alpha", "zh-CN", &pack("alpha", &[])), I18nResult::Duplicate);
    }

    #[test]
    fn duplicate_pack_is_replaced_only_after_explicit_removal() {
        let mut i = PluginI18n::new();
        let p = pack("alpha", &[("plugin.alpha.k", "K")]);
        i.register_pack("alpha", "zh-CN", &p);
        assert_eq!(i.t("zh-CN", "plugin.alpha.k"), "K");
        assert!(i.remove_pack("alpha", "zh-CN"));
        assert_eq!(i.t("zh-CN", "plugin.alpha.k"), "plugin.alpha.k");
        assert_eq!(i.pack_count(), 0);
    }

    #[test]
    fn unload_drops_only_that_plugins_packs() {
        let mut i = PluginI18n::new();
        i.register_pack("alpha", "zh-CN", &pack("alpha", &[("plugin.alpha.k", "A")]));
        i.register_pack("beta", "zh-CN", &pack("beta", &[("plugin.beta.k", "B")]));
        i.unload("alpha");
        assert_eq!(i.t("zh-CN", "plugin.alpha.k"), "plugin.alpha.k");
        assert_eq!(i.t("zh-CN", "plugin.beta.k"), "B");
        assert_eq!(i.snapshot()["packs"], 1);
    }
}
