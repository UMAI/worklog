//! Local scratch storage for the capture prototype.
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};

pub fn directory() -> PathBuf {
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

pub fn add_tag(tags: &mut Vec<String>, tag: &str) {
    let tag = tag.trim();
    if !tag.is_empty() && !tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
        tags.push(tag.to_owned());
    }
}

#[derive(Serialize, Deserialize)]
struct Capture {
    created_at: String,
    date: String,
    tags: Vec<String>,
    body: String,
}

impl Draft {
    fn validate(&self) -> Result<Capture, String> {
        if self.body.trim().is_empty() {
            return Err("Write something before saving.".into());
        }
        let now = Local::now();
        let date = self.date.trim();
        let date = if date.is_empty() {
            now.date_naive()
        } else {
            NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map_err(|_| "Use a valid date in YYYY-MM-DD format.")?
        };
        let mut tags = vec![];
        for tag in &self.tags {
            add_tag(&mut tags, tag);
        }
        for tag in self.pending_tag.split_whitespace() {
            add_tag(&mut tags, tag);
        }
        Ok(Capture {
            created_at: now.to_rfc3339(),
            date: date.to_string(),
            tags,
            body: self.body.clone(),
        })
    }
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn draft_path(&self) -> PathBuf {
        // Preserve drafts made with the original GTK prototype.
        self.dir.join("gtk.draft.json")
    }

    pub fn resume(&self) -> Result<Draft, String> {
        match fs::read(self.draft_path()) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("Draft unreadable: {e}"))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Draft::default()),
            Err(e) => Err(format!("Cannot read draft: {e}")),
        }
    }

    pub fn discard(&self) -> Result<(), String> {
        match fs::remove_file(self.draft_path()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Cannot clear draft: {e}")),
        }
    }

    pub fn pause(&self, draft: &Draft) -> Result<(), String> {
        if draft == &Draft::default() {
            return self.discard();
        }
        let write = || -> io::Result<()> {
            fs::create_dir_all(&self.dir)?;
            let temp = self.draft_path().with_extension("tmp");
            let mut file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .mode(0o600)
                .open(&temp)?;
            serde_json::to_writer(&mut file, draft)?;
            fs::rename(temp, self.draft_path())
        };
        write().map_err(|e| format!("Cannot keep draft: {e}"))
    }

    pub fn save(&self, draft: &Draft) -> Result<(), String> {
        let capture = draft.validate()?;
        let append = || -> io::Result<()> {
            let mut line = serde_json::to_vec(&capture)?;
            line.push(b'\n');
            fs::create_dir_all(&self.dir)?;
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(self.dir.join("captures.jsonl"))?;
            file.write_all(&line)
        };
        append().map_err(|e| format!("Cannot save entry: {e}"))?;
        // Never invite a second submission after an append succeeded.
        if let Err(e) = self.discard() {
            eprintln!("Entry saved. {e}");
        }
        Ok(())
    }

    pub fn tags(&self) -> BTreeSet<String> {
        let Ok(file) = File::open(self.dir.join("captures.jsonl")) else {
            return BTreeSet::new();
        };
        BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<Capture>(&line).ok())
            .flat_map(|entry| entry.tags)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_blank_entries_and_invalid_dates() {
        let mut draft = Draft {
            body: " \n ".into(),
            ..Draft::default()
        };
        assert!(draft.validate().is_err());
        draft.body = "Hello".into();
        draft.date = "2026-02-29".into();
        assert!(draft.validate().is_err());
    }

    #[test]
    fn pause_resume_and_save_keep_only_one_entry() {
        let dir = env::temp_dir().join(format!("worklog-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let store = Store::new(dir.clone());
        let draft = Draft {
            body: "C# #4312\n- café\n  - ✅".into(),
            tags: vec!["ops".into()],
            pending_tag: "backend".into(),
            date: "2024-02-29".into(),
        };
        store.pause(&draft).unwrap();
        assert_eq!(store.resume().unwrap(), draft);
        assert!(!dir.join("captures.jsonl").exists());
        store.save(&draft).unwrap();
        assert_eq!(store.resume().unwrap(), Draft::default());
        assert_eq!(
            store.tags(),
            BTreeSet::from(["backend".into(), "ops".into()])
        );
        let output = fs::read_to_string(dir.join("captures.jsonl")).unwrap();
        assert_eq!(output.lines().count(), 1);
        let row: Capture = serde_json::from_str(&output).unwrap();
        assert_eq!(row.body, draft.body);
        assert_eq!(row.date, draft.date);
        assert_eq!(row.tags, ["ops", "backend"]);
        store.pause(&draft).unwrap();
        store.discard().unwrap();
        assert_eq!(store.resume().unwrap(), Draft::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legacy_labels_and_pending_words_survive_saving() {
        let mut draft: Draft = serde_json::from_str(
            r#"{"body":"Some text","tags":"code review, ops, OPS, ","date":""}"#,
        )
        .unwrap();
        assert_eq!(draft.tags, ["code review", "ops"]);
        draft.pending_tag = "  Ops  ui\tdeploy ".into();
        assert_eq!(
            draft.validate().unwrap().tags,
            ["code review", "ops", "ui", "deploy"]
        );
    }

    #[test]
    fn reads_entries_with_the_original_ui_field() {
        let line = r#"{"ui":"gtk","created_at":"2026-03-01T10:00:00+01:00","date":"2026-03-01","tags":["ops"],"body":"Release"}"#;
        let entry: Capture = serde_json::from_str(line).unwrap();
        assert_eq!(entry.tags, ["ops"]);
    }
}
