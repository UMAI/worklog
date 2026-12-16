use crate::Entry;
use anyhow::{Context, Result};
use std::{
    collections::HashMap,
    env, fs,
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use walkdir::WalkDir;

pub fn directory() -> PathBuf {
    let var = |key| {
        env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("WORKLOG_ROOT").unwrap_or_else(|| {
        var("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| {
                var("HOME")
                    .expect("Set HOME, XDG_DATA_HOME or WORKLOG_ROOT")
                    .join(".local/share")
            })
            .join("worklog")
    })
}

#[derive(Clone)]
pub struct Store {
    entries_dir: PathBuf,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub entries: Vec<Entry>,
    pub issues: Vec<anyhow::Error>,
}

impl Store {
    pub fn new(journal: impl AsRef<Path>) -> Self {
        Self {
            entries_dir: journal.as_ref().join("entries"),
        }
    }

    /// Publish only a complete file. Never replace an entry, even on a name collision.
    pub fn add(
        &self,
        body: String,
        date: Option<chrono::NaiveDate>,
        tags: Vec<String>,
    ) -> Result<PathBuf> {
        let entry = Entry::new(body, date, tags)?;
        let created = entry.created_at;
        let dir = self.entries_dir.join(created.format("%Y").to_string());
        let name = format!(
            "{}_{}",
            created.format("%Y-%m-%d_%H%M%S"),
            &entry.id.to_string()[..8]
        );
        let markdown = entry.to_markdown()?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .with_context(|| format!("Cannot create {}", dir.display()))?;
        publish(&dir, &name, &markdown)
            .with_context(|| format!("Cannot save entry in {}", dir.display()))
    }

    pub fn read(path: &Path) -> Result<Entry> {
        let text =
            fs::read_to_string(path).with_context(|| format!("Cannot read {}", path.display()))?;
        Entry::from_markdown(&text).with_context(|| format!("Cannot parse {}", path.display()))
    }

    /// Scan all creation years, including renamed and backdated entries.
    pub fn scan(&self) -> Scan {
        let mut result = Scan::default();
        match fs::metadata(&self.entries_dir) {
            Ok(meta) if meta.is_dir() => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return result,
            _ => {
                result.issues.push(anyhow::anyhow!(
                    "Cannot open entries directory {}",
                    self.entries_dir.display()
                ));
                return result;
            }
        }
        let mut seen = HashMap::<_, PathBuf>::new();
        let files = WalkDir::new(&self.entries_dir)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|f| {
                f.depth() == 0 || !f.file_name().as_encoded_bytes().starts_with(b".")
            });
        for item in files {
            let file = match item {
                Ok(f) => f,
                Err(err) => {
                    result.issues.push(err.into());
                    continue;
                }
            };
            let path = file.path();
            if !file.file_type().is_file() || path.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            let entry = match Self::read(path) {
                Ok(entry) => entry,
                Err(err) => {
                    result.issues.push(err);
                    continue;
                }
            };
            if let Some(first) = seen.get(&entry.id) {
                result.issues.push(anyhow::anyhow!(
                    "Duplicate ID {} in {} and {}",
                    entry.id,
                    first.display(),
                    path.display()
                ));
                continue;
            }
            seen.insert(entry.id, path.to_owned());
            result.entries.push(entry);
        }
        result
    }
}

fn publish(dir: &Path, name: &str, markdown: &str) -> io::Result<PathBuf> {
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(markdown.as_bytes())?;
    temp.as_file().sync_all()?;
    let path = dir.join(format!("{name}.md"));
    match temp.persist_noclobber(&path) {
        Ok(_) => Ok(path),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
            // A short ID is a browsing aid. The full UUID in the header is authoritative.
            let fallback = dir.join(format!("{name}_{}.md", uuid::Uuid::new_v4()));
            e.file.persist_noclobber(&fallback).map_err(|e| e.error)?;
            Ok(fallback)
        }
        Err(e) => Err(e.error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colliding_names_never_replace_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = publish(dir.path(), "same", "one").unwrap();
        let second = publish(dir.path(), "same", "two").unwrap();
        assert_eq!(fs::read_to_string(first).unwrap(), "one");
        assert_eq!(fs::read_to_string(second).unwrap(), "two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
