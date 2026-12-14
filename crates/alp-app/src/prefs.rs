//! Preferences skeleton, stored as JSON in the user's config directory.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub font_size: f32,
    /// `system`, `light` or `dark`.
    pub appearance: String,
    pub recent_files: Vec<PathBuf>,
    /// The welcome screen has been shown once (spec §7.10); it is re-openable from Help.
    pub welcome_seen: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            appearance: "system".into(),
            recent_files: Vec::new(),
            welcome_seen: false,
        }
    }
}

impl Prefs {
    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("Alpana").join("preferences.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = Self::path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }

    pub fn add_recent(&mut self, p: PathBuf) {
        self.recent_files.retain(|x| x != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_files_dedupe_and_cap() {
        let mut p = Prefs::default();
        for i in 0..15 {
            p.add_recent(PathBuf::from(format!("/f{i}")));
        }
        p.add_recent(PathBuf::from("/f14"));
        assert_eq!(p.recent_files.len(), 10);
        assert_eq!(p.recent_files[0], PathBuf::from("/f14"));
    }

    #[test]
    fn the_welcome_flag_defaults_to_unseen_and_round_trips() {
        let p: Prefs = serde_json::from_str("{}").unwrap();
        assert!(!p.welcome_seen);
        let q: Prefs = serde_json::from_str(r#"{"welcome_seen": true}"#).unwrap();
        assert!(q.welcome_seen);
        let json = serde_json::to_string(&q).unwrap();
        assert!(serde_json::from_str::<Prefs>(&json).unwrap().welcome_seen);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let p: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(p, Prefs::default());
    }
}
