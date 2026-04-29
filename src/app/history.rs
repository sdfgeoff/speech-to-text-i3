use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub text: String,
    pub created_unix_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedHistory {
    entries: Vec<HistoryEntry>,
}

#[derive(Debug, Clone)]
pub struct HistoryStore {
    limit: usize,
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn load_or_create(path: &Path, limit: usize) -> Result<Self> {
        if !path.exists() {
            let store = Self {
                limit,
                entries: Vec::new(),
            };
            store.save(path)?;
            return Ok(store);
        }

        let raw = fs::read_to_string(path)
            .with_context(|| format!("read history file {}", path.display()))?;
        let mut persisted: PersistedHistory = serde_json::from_str(&raw)
            .with_context(|| format!("parse history file {}", path.display()))?;

        if persisted.entries.len() > limit {
            persisted.entries.truncate(limit);
        }

        Ok(Self {
            limit,
            entries: persisted.entries,
        })
    }

    pub fn push(&mut self, entry: HistoryEntry) {
        self.entries.insert(0, entry);
        if self.entries.len() > self.limit {
            self.entries.truncate(self.limit);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let persisted = PersistedHistory {
            entries: self.entries.clone(),
        };
        let raw = serde_json::to_string_pretty(&persisted).context("serialize history")?;
        fs::write(path, raw).with_context(|| format!("write history file {}", path.display()))
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn push_respects_limit_and_order() {
        let mut store = HistoryStore {
            limit: 2,
            entries: vec![],
        };
        store.push(HistoryEntry {
            text: "one".into(),
            created_unix_ms: 1,
        });
        store.push(HistoryEntry {
            text: "two".into(),
            created_unix_ms: 2,
        });
        store.push(HistoryEntry {
            text: "three".into(),
            created_unix_ms: 3,
        });

        assert_eq!(store.entries.len(), 2);
        assert_eq!(store.entries[0].text, "three");
        assert_eq!(store.entries[1].text, "two");
    }

    #[test]
    fn persists_and_loads() {
        let temp = tempdir().expect("tempdir");
        let path = temp.path().join("history.json");

        let mut store = HistoryStore::load_or_create(&path, 10).expect("create store");
        store.push(HistoryEntry {
            text: "hello".into(),
            created_unix_ms: 10,
        });
        store.save(&path).expect("save history");

        let loaded = HistoryStore::load_or_create(&path, 10).expect("load history");
        assert_eq!(loaded.entries().len(), 1);
        assert_eq!(loaded.entries()[0].text, "hello");
    }
}
