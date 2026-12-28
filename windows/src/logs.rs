//! The activity log: bounded, with a level and a source for every entry.
use crate::features::now_ms;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::VecDeque;

const MAX: usize = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    #[default]
    Warning,
    Info,
    Debug,
}

impl Level {
    /// Xray announces that it is ready with a warning, so it must always report those.
    pub fn for_core(self) -> &'static str {
        match self {
            Level::Error | Level::Warning => "warning",
            Level::Info => "info",
            Level::Debug => "debug",
        }
    }
}

/// Also reads the on/off switch that profiles and backups had before levels existed.
pub fn read_level<'de, D: Deserializer<'de>>(source: D) -> Result<Level, D::Error> {
    Ok(match serde_json::Value::deserialize(source)? {
        serde_json::Value::Bool(true) => Level::Debug,
        value => serde_json::from_value(value).unwrap_or_default(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    App,
    Core,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    ts_ms: u64,
    pub level: Level,
    source: Source,
    pub text: String,
}

#[derive(Default)]
pub struct Log {
    entries: VecDeque<Entry>,
    generation: u64,
    pub paused: bool,
    /// The least severe core message to keep. The app's own few entries are always kept.
    pub level: Level,
}

impl Log {
    pub fn push(&mut self, entry: Entry) {
        if self.paused {
            return;
        }
        if self.entries.len() == MAX {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn app(&mut self, level: Level, text: String) {
        self.push(Entry {
            ts_ms: now_ms(),
            level,
            source: Source::App,
            text,
        });
    }

    pub fn core(&mut self, line: &str) {
        let (level, text) = parse(line);
        if level <= self.level && !text.is_empty() {
            self.push(Entry {
                ts_ms: now_ms(),
                level,
                source: Source::Core,
                text: text.chars().take(1000).collect(),
            });
        }
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.iter().cloned().collect()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.entries.clear();
            self.generation = self.generation.wrapping_add(1);
        }
    }
}

/// Xray writes "2026/01/31 10:20:30.123456 [Warning] message". A fatal startup error has no level.
fn parse(line: &str) -> (Level, &str) {
    let line = line.trim();
    let tagged = [
        ("[Error] ", Level::Error),
        ("[Warning] ", Level::Warning),
        ("[Info] ", Level::Info),
        ("[Debug] ", Level::Debug),
    ]
    .into_iter()
    .find_map(|(tag, level)| {
        let (before, text) = line.split_once(tag)?;
        before
            .chars()
            .all(|c| c.is_ascii_digit() || "/:. ".contains(c))
            .then_some((level, text))
    });
    tagged.unwrap_or_else(|| {
        let failed = line.starts_with("Failed") || line.starts_with("panic:");
        (if failed { Level::Error } else { Level::Info }, line)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_changes_only_with_visible_entries() {
        let mut log = Log::default();
        log.clear();
        assert_eq!(log.generation(), 0);
        log.app(Level::Info, "configured".into());
        assert_eq!(log.generation(), 1);
        log.paused = true;
        log.app(Level::Warning, "not recorded".into());
        assert_eq!(log.generation(), 1);
        log.clear();
        assert_eq!(log.generation(), 2);
        log.clear();
        assert_eq!(log.generation(), 2);
    }

    #[test]
    fn core_lines_are_kept_by_level() {
        let lines = [
            "Xray 26.11.9 (Xray, Penetrates Everything.)",
            "2026/12/22 11:33:01.123456 [Debug] app/dns: lookup",
            "2026/12/22 11:33:01.123456 [Info] [12] proxy: about [Error] pages",
            "2026/12/22 11:33:01.123456 [Warning] core: Xray 26.11.9 started",
            "[Error] transport: refused",
            "Failed to start: main: bad config",
        ];
        for (level, kept) in [
            (Level::Error, 2),
            (Level::Warning, 3),
            (Level::Info, 5),
            (Level::Debug, 6),
        ] {
            let mut log = Log {
                level,
                ..Default::default()
            };
            lines.iter().for_each(|line| log.core(line));
            assert_eq!(log.entries().len(), kept, "{level:?}");
            log.app(Level::Info, "Started".into());
            assert_eq!(log.entries().len(), kept + 1);
        }
        assert_eq!(
            parse(lines[2]),
            (Level::Info, "[12] proxy: about [Error] pages")
        );
        let mut log = Log::default();
        (0..MAX + 5).for_each(|n| log.app(Level::Info, n.to_string()));
        assert_eq!(log.entries().len(), MAX);
        assert_eq!(log.entries()[0].text, "5");
    }

    #[test]
    fn levels_replace_the_old_switch() {
        let level = |json| {
            serde_json::from_str::<crate::profile::Preferences>(json)
                .unwrap()
                .log_level
        };
        assert_eq!(level("{}"), Level::Warning);
        assert_eq!(level(r#"{"verbose":true}"#), Level::Debug);
        assert_eq!(level(r#"{"verbose":false}"#), Level::Warning);
        assert_eq!(level(r#"{"logLevel":"error"}"#), Level::Error);
        assert_eq!(level(r#"{"logLevel":"later"}"#), Level::Warning);
    }
}
