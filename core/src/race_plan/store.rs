//! What the driver typed, on disk.
//!
//! **A file of its own beside the settings.** Both front ends hold the whole
//! configuration in memory and write all of it when one setting changes, so a
//! plan kept in there would be put back to an hour ago by whichever of them
//! saved last. This is read by both and written only when a number is typed.

use super::Typed;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Fifteen numbers. Anything longer is not this file.
const LARGEST: u64 = 16 * 1024;

#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
    seen: Option<SystemTime>,
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

impl Store {
    pub fn new() -> Self {
        Self::in_dir(&crate::config::app_dir())
    }

    pub fn in_dir(dir: &Path) -> Self {
        Self {
            path: dir.join("race_plan.json"),
            seen: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What was typed, if the file has changed since it was last read here.
    ///
    /// A missing, broken or oversized file is nothing typed: a plan is
    /// retyped in a minute and is not worth refusing to start over.
    pub fn changed(&mut self) -> Option<Typed> {
        let when = std::fs::metadata(&self.path)
            .and_then(|about| about.modified())
            .ok()?;
        if self.seen == Some(when) {
            return None;
        }
        self.seen = Some(when);
        Some(self.load())
    }

    pub fn load(&self) -> Typed {
        let mut text = String::new();
        let read = std::fs::File::open(&self.path)
            .and_then(|file| file.take(LARGEST).read_to_string(&mut text));
        match read {
            Ok(_) => serde_json::from_str::<Typed>(&text)
                .unwrap_or_default()
                .sane(),
            Err(_) => Typed::default(),
        }
    }

    pub fn save(&self, typed: &Typed) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&typed.sane()).map_err(std::io::Error::other)?;
        crate::atomic_file::write_atomic(&self.path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race_plan::Kind;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("race-plan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        dir
    }

    #[test]
    fn what_was_typed_comes_back_and_a_change_is_noticed_once() {
        let dir = scratch("round");
        let mut store = Store::in_dir(&dir);
        assert_eq!(store.changed(), None, "nothing was ever typed");
        let typed = Typed {
            race_minutes: Some(60.0),
            pit_loss_s: Some(31.5),
            follow: Some(Kind::Safest),
            ..Typed::default()
        };
        store.save(&typed).expect("a folder that can be written");
        assert_eq!(store.changed(), Some(typed));
        assert_eq!(store.changed(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A file from a build that knew fewer fields, and one from a build that
    /// knew more.
    #[test]
    fn a_file_from_another_version_still_loads() {
        let dir = scratch("old");
        let store = Store::in_dir(&dir);
        std::fs::write(store.path(), r#"{"race_laps": 30, "something_new": [1]}"#).expect("write");
        let typed = store.load();
        assert_eq!(typed.race_laps, Some(30));
        assert!(typed.refuelling, "allowed unless somebody said otherwise");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_hostile_file_is_nothing_typed() {
        let dir = scratch("hostile");
        let store = Store::in_dir(&dir);
        for text in [
            "",
            "{",
            "null",
            r#"{"race_laps": -4}"#,
            r#"{"tank_l": "big"}"#,
        ] {
            std::fs::write(store.path(), text).expect("write");
            assert_eq!(store.load(), Typed::default(), "{text}");
        }
        std::fs::write(
            store.path(),
            r#"{"race_laps": 4000000000, "tank_l": -5, "lap_time_s": 1e300, "mandatory_stops": 9999}"#,
        )
        .expect("write");
        let typed = store.load();
        assert_eq!(
            (typed.race_laps, typed.tank_l, typed.lap_time_s),
            (None, None, None)
        );
        assert_eq!(typed.mandatory_stops, 50);
        std::fs::write(store.path(), " ".repeat(200_000)).expect("write");
        assert_eq!(store.load(), Typed::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
