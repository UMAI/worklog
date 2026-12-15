//! Worklog entries and local Markdown storage, shared by capture and CLI clients.
mod store;
pub use store::{Scan, Store, directory};

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, FixedOffset, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    pub created_at: DateTime<FixedOffset>,
    pub date: NaiveDate,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(skip)]
    pub body: String,
}

impl Entry {
    pub fn new(body: String, date: Option<NaiveDate>, tags: Vec<String>) -> Result<Self> {
        let now = Local::now().fixed_offset();
        Self {
            id: Uuid::new_v4(),
            created_at: now,
            date: date.unwrap_or_else(|| now.date_naive()),
            tags,
            body,
        }
        .validated()
    }

    fn validated(mut self) -> Result<Self> {
        ensure!(
            !self.body.trim().is_empty(),
            "Write something before saving."
        );
        for tag in std::mem::take(&mut self.tags) {
            add_tag(&mut self.tags, &tag);
        }
        Ok(self)
    }

    pub fn to_markdown(&self) -> Result<String> {
        let header = serde_saphyr::to_string(self)?;
        Ok(format!(
            "---\n{}\n---\n\n{}",
            header.trim_end_matches('\n'),
            self.body
        ))
    }

    pub fn from_markdown(text: &str) -> Result<Self> {
        let (first, rest) = text.split_once('\n').context("Missing frontmatter")?;
        ensure!(first.trim_end() == "---", "Expected opening ---");
        let mut end = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                let mut entry: Self =
                    serde_saphyr::from_str(&rest[..end]).context("Invalid YAML frontmatter")?;
                let body = &rest[end + line.len()..];
                // Strip only the optional separator line. Markdown whitespace is significant.
                entry.body = body
                    .strip_prefix("\r\n")
                    .or_else(|| body.strip_prefix('\n'))
                    .unwrap_or(body)
                    .to_owned();
                return entry.validated();
            }
            end += line.len();
        }
        anyhow::bail!("Missing closing ---")
    }
}

pub fn add_tag(tags: &mut Vec<String>, tag: &str) {
    let tag = tag.trim();
    let key = tag.to_lowercase();
    if !tag.is_empty() && !tags.iter().any(|t| t.to_lowercase() == key) {
        tags.push(tag.to_owned());
    }
}
