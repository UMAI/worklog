//! Existing prototype draft protocol, kept separate from journal storage.
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, OpenOptions},
    io,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};
use worklog::{Store, add_tag};

fn directory() -> PathBuf {
    let var = |key| {
        env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("WORKLOG_DIR").unwrap_or_else(|| {
        var("XDG_STATE_HOME")
            .unwrap_or_else(|| {
                var("HOME")
                    .expect("Set HOME or WORKLOG_DIR")
                    .join(".local/state")
            })
            .join("worklog-prototype")
    })
}

#[derive(Default, Debug, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    pub body: String,
    #[serde(deserialize_with = "read_tags")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pending_tag: String,
    pub date: String,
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
    pub fn save(mut self, store: &Store) -> Result<(), String> {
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
            .map_err(|e| format!("{e:#}"))?;
        // Never invite a second submission after an entry has been published.
        if let Err(e) = discard() {
            eprintln!("Entry saved. {e}");
        }
        Ok(())
    }
}

fn draft_path() -> PathBuf {
    // Preserve drafts made with the original GTK prototype.
    directory().join("gtk.draft.json")
}

pub fn resume() -> Result<Draft, String> {
    match fs::read(draft_path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("Draft unreadable: {e}")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Draft::default()),
        Err(e) => Err(format!("Cannot read draft: {e}")),
    }
}

pub fn discard() -> Result<(), String> {
    match fs::remove_file(draft_path()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot clear draft: {e}")),
    }
}

pub fn pause(draft: &Draft) -> Result<(), String> {
    if draft == &Draft::default() {
        return discard();
    }
    let write = || -> io::Result<()> {
        fs::create_dir_all(directory())?;
        let temp = draft_path().with_extension("tmp");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?;
        serde_json::to_writer(&mut file, draft)?;
        fs::rename(temp, draft_path())
    };
    write().map_err(|e| format!("Cannot keep draft: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
