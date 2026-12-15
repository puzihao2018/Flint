use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::Mutex};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en")]
    English,
}
/// Light or dark colours; `system` follows the operating system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    pub language: Language,
    pub locale: String,
    /// Look for a newer Flint release on GitHub at launch and twice a day.
    #[serde(default = "enabled", rename = "checkUpdates")]
    pub check_updates: bool,
    #[serde(default)]
    pub theme: Theme,
}
fn enabled() -> bool {
    true
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::System,
            locale: "en".into(),
            check_updates: true,
            theme: Theme::System,
        }
    }
}
pub struct PreferenceStore {
    path: PathBuf,
    value: Mutex<Preferences>,
}
pub fn resolve_locale(language: &Language, system: &str) -> &'static str {
    match language {
        Language::Chinese => "zh-CN",
        Language::English => "en",
        Language::System if system.to_ascii_lowercase().starts_with("zh") => "zh-CN",
        Language::System => "en",
    }
}
impl PreferenceStore {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        let path = root.join("preferences.json");
        let mut value: Preferences = if path.exists() {
            serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        } else {
            Preferences::default()
        };
        value.locale = resolve_locale(&value.language, &value.locale).into();
        Ok(Self {
            path,
            value: Mutex::new(value),
        })
    }
    pub fn get(&self) -> Preferences {
        self.value.lock().unwrap().clone()
    }
    pub fn set(&self, language: Option<Language>, system: &str) -> Result<Preferences, String> {
        self.update(|current| {
            let language = language.unwrap_or_else(|| current.language.clone());
            Preferences {
                locale: resolve_locale(&language, system).into(),
                language,
                ..current.clone()
            }
        })
    }
    pub fn set_theme(&self, theme: Theme) -> Result<Preferences, String> {
        self.update(|current| Preferences {
            theme,
            ..current.clone()
        })
    }
    pub fn set_check_updates(&self, check_updates: bool) -> Result<Preferences, String> {
        self.update(|current| Preferences {
            check_updates,
            ..current.clone()
        })
    }
    fn update(
        &self,
        change: impl FnOnce(&Preferences) -> Preferences,
    ) -> Result<Preferences, String> {
        let mut guard = self.value.lock().unwrap();
        let next = change(&guard);
        if *guard == next && self.path.exists() {
            return Ok(next);
        }
        fs::create_dir_all(self.path.parent().unwrap()).map_err(|e| e.to_string())?;
        let temp = self.path.with_extension("json.tmp");
        fs::write(
            &temp,
            serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        fs::rename(&temp, &self.path).map_err(|e| e.to_string())?;
        *guard = next.clone();
        Ok(next)
    }
}
// Native menu text and the React views share the same translation resources.
pub fn text(locale: &str, key: &str) -> String {
    let source = if locale == "en" {
        include_str!("../../src/locales/en.json")
    } else {
        include_str!("../../src/locales/zh-CN.json")
    };
    let values: serde_json::Value = serde_json::from_str(source).expect("valid locale catalog");
    values[key].as_str().unwrap_or(key).to_owned()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_fallback_persistence_and_failed_save() {
        let root = tempfile::tempdir().unwrap();
        let store = PreferenceStore::new(root.path().into()).unwrap();
        assert_eq!(store.get().language, Language::System);
        assert_eq!(store.set(None, "zh-Hant-TW").unwrap().locale, "zh-CN");
        assert_eq!(
            store.set(Some(Language::English), "zh-CN").unwrap().locale,
            "en"
        );
        let reopened = PreferenceStore::new(root.path().into()).unwrap();
        assert_eq!(reopened.get(), store.get());
        assert_eq!(store.set(None, "zh-CN").unwrap().locale, "en");
        assert_eq!(
            store.set(Some(Language::System), "fr-FR").unwrap().locale,
            "en"
        );
        assert_eq!(resolve_locale(&Language::Chinese, "en-US"), "zh-CN");
        // Files written before update checks existed keep checking for updates.
        let legacy: Preferences =
            serde_json::from_str(r#"{"language":"en","locale":"en"}"#).unwrap();
        assert!(legacy.check_updates);
        assert_eq!(legacy.theme, Theme::System);
        assert_eq!(store.set_theme(Theme::Dark).unwrap().theme, Theme::Dark);
        assert_eq!(
            PreferenceStore::new(root.path().into())
                .unwrap()
                .get()
                .theme,
            Theme::Dark
        );
        assert!(serde_json::from_str::<Theme>("\"dark\"").is_ok());
        store.set_theme(Theme::System).unwrap();
        assert!(!store.set_check_updates(false).unwrap().check_updates);
        assert!(
            !store
                .set(Some(Language::System), "fr-FR")
                .unwrap()
                .check_updates
        );
        assert!(
            !PreferenceStore::new(root.path().into())
                .unwrap()
                .get()
                .check_updates
        );
        assert!(store.set_check_updates(true).unwrap().check_updates);
        fs::create_dir(root.path().join("preferences.json.tmp")).unwrap();
        assert!(store.set(Some(Language::Chinese), "en-US").is_err());
        assert_eq!(store.get().language, Language::System);
        assert_eq!(
            PreferenceStore::new(root.path().into()).unwrap().get(),
            store.get()
        );
        assert!(serde_json::from_str::<Language>("\"unknown\"").is_err());
        assert_eq!(text("en", "打开 Flint"), "Open Flint");
        assert_eq!(text("zh-CN", "打开 Flint"), "打开 Flint");
    }
}
