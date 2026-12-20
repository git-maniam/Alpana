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
        let Some(text) = Self::path().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("preferences are unreadable, using defaults: {e}");
            Self::default()
        })
    }

    pub fn save(&self) {
        if let Err(e) = self.try_save() {
            tracing::warn!("could not save preferences: {e}");
        }
    }

    fn try_save(&self) -> std::io::Result<()> {
        let Some(p) = Self::path() else { return Ok(()) };
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Write beside the file, then rename, so a crash never leaves half a preferences file.
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &p).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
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
