//! One shared capture draft per journal, separate from published entries.
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use worklog::{Store, add_tag};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    #[default]
    Body,
    Tags,
    Date,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    pub body: String,
    #[serde(deserialize_with = "read_tags")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pending_tag: String,
    pub date: String,
    #[serde(default)]
    pub focus: Field,
    #[serde(default)]
    pub cursor: Option<i32>,
}

// Earlier drafts used one comma-separated field, including multi-word labels.
fn read_tags<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Tags {
        List(Vec<String>),
        Legacy(String),
    }
    let mut tags = Vec::new();
    match Tags::deserialize(input)? {
        Tags::List(items) => items.iter().for_each(|t| add_tag(&mut tags, t)),
        Tags::Legacy(text) => text.split(',').for_each(|t| add_tag(&mut tags, t)),
    }
    Ok(tags)
}

impl Draft {
    fn is_empty(&self) -> bool {
        self.body.is_empty()
            && self.tags.is_empty()
            && self.pending_tag.is_empty()
            && self.date.is_empty()
    }

    fn publish(mut self, store: &Store) -> Result<(), String> {
        let date = self.date.trim();
        let date = if date.is_empty() {
            None
        } else {
            Some(
                NaiveDate::parse_from_str(date, "%Y-%m-%d")
                    .map_err(|_| "Use a valid date in YYYY-MM-DD format.")?,
            )
        };
        self.tags
            .extend(self.pending_tag.split_whitespace().map(str::to_owned));
        store
            .add(self.body, date, self.tags)
            .map(|_| ())
            .map_err(|e| format!("{e:#}"))
    }
}

pub struct DraftFile {
    path: PathBuf,
    last: RefCell<Draft>,
}

impl DraftFile {
    pub fn new(journal: &Path) -> Self {
        Self {
            path: journal.join("drafts/current.json"),
            last: RefCell::default(),
        }
    }

    pub fn resume(&self) -> Result<Draft, String> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Draft::default()),
            Err(e) => return Err(format!("Cannot read draft: {e}")),
        };
        let draft: Draft =
            serde_json::from_slice(&bytes).map_err(|e| format!("Draft unreadable: {e}"))?;
        self.last.replace(draft.clone());
        Ok(draft)
    }

    pub fn has_draft(&self) -> bool {
        !self.last.borrow().is_empty()
    }

    pub fn discard(&self) -> Result<(), String> {
        // An untouched window has no draft to remove, even if a sync arrives.
        if !self.has_draft() {
            return Ok(());
        }
        match fs::remove_file(&self.path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("Cannot clear draft: {e}")),
        }
        self.last.take();
        Ok(())
    }

    pub fn persist(&self, draft: Draft) -> Result<(), String> {
        // Avoid syncing the same contents again when focus leaves after autosave.
        if draft == *self.last.borrow() {
            return Ok(());
        }
        if draft.is_empty() {
            return self.discard();
        }
        let write = || -> io::Result<()> {
            let dir = self.path.parent().unwrap();
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            let mut temp = NamedTempFile::new_in(dir)?;
            serde_json::to_writer(&mut temp, &draft)?;
            temp.as_file().sync_all()?;
            temp.persist(&self.path)?;
            Ok(())
        };
        write().map_err(|e| format!("Cannot keep draft: {e}"))?;
        self.last.replace(draft);
        Ok(())
    }

    pub fn submit(&self, draft: Draft, store: &Store) -> Result<(), String> {
        draft.publish(store)?;
        // Never invite a second submission after an entry has been published.
        if let Err(e) = self.discard() {
            eprintln!("Entry saved. {e}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_draft_restores_incomplete_input_and_clears_after_submission() {
        let journal = tempfile::tempdir().unwrap();
        let store = Store::new(journal.path());
        let desktop = DraftFile::new(journal.path());
        let draft = Draft {
            body: "Title\nSee also: ".into(),
            tags: vec!["design".into()],
            pending_tag: "rev".into(),
            date: "2026-02-2".into(),
            focus: Field::Tags,
            cursor: Some(2),
        };
        desktop.persist(draft.clone()).unwrap();
        assert!(journal.path().join("drafts/current.json").is_file());
        let laptop = DraftFile::new(journal.path());
        let mut restored = laptop.resume().unwrap();
        assert_eq!(restored, draft);
        restored.body.push_str("https://example.com");
        laptop.persist(restored.clone()).unwrap();
        assert_eq!(desktop.resume().unwrap(), restored);
        assert!(store.scan().entries.is_empty());
        restored.date.push('9');
        assert!(laptop.submit(restored.clone(), &store).is_err());
        assert!(laptop.path.is_file());
        restored.date = "2026-02-28".into();
        laptop.submit(restored, &store).unwrap();
        assert!(!laptop.path.exists());
        let scan = store.scan();
        assert_eq!(scan.entries.len(), 1);
        assert_eq!(scan.entries[0].tags, ["design", "rev"]);
    }

    #[test]
    fn empty_or_discarded_capture_leaves_no_draft() {
        let journal = tempfile::tempdir().unwrap();
        let file = DraftFile::new(journal.path());
        let empty = Draft {
            focus: Field::Date,
            cursor: Some(0),
            ..Draft::default()
        };
        file.persist(empty.clone()).unwrap();
        assert!(!file.path.exists());
        for draft in [
            Draft {
                date: "202".into(),
                ..Draft::default()
            },
            Draft {
                pending_tag: "ui".into(),
                ..Draft::default()
            },
            Draft {
                tags: vec!["ui".into()],
                ..Draft::default()
            },
        ] {
            file.persist(draft.clone()).unwrap();
            assert_eq!(file.resume().unwrap(), draft);
            file.persist(empty.clone()).unwrap();
            assert!(!file.path.exists());
        }
        file.persist(Draft {
            body: "discard".into(),
            ..Draft::default()
        })
        .unwrap();
        file.discard().unwrap();
        assert!(!file.path.exists());
        assert!(!journal.path().join("entries").exists());
    }

    #[test]
    fn legacy_draft_preserves_multiword_tags_and_pending_input() {
        let mut draft: Draft = serde_json::from_str(
            r#"{"body":"Some text","tags":"code review, ops, OPS, ","date":""}"#,
        )
        .unwrap();
        assert_eq!(draft.tags, ["code review", "ops"]);
        draft.pending_tag = "deploy".into();
        let data = serde_json::to_string(&draft).unwrap();
        assert_eq!(serde_json::from_str::<Draft>(&data).unwrap(), draft);
    }
}
