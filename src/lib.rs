//! Worklog entries and local Markdown storage, shared by capture, review and CLI clients.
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

/// Weeks follow the work date, even for backdated entries and across New Year.
pub fn monday(date: NaiveDate) -> NaiveDate {
    use chrono::Datelike;
    date - chrono::Days::new(date.weekday().num_days_from_monday().into())
}

#[derive(Default, PartialEq)]
pub struct Filter {
    pub text: String,
    pub tag: Option<String>,
    pub from: Option<NaiveDate>,
    pub through: Option<NaiveDate>,
}

impl Filter {
    /// Return newest work first, breaking ties by capture time.
    pub fn weeks<'a>(
        &self,
        entries: &'a [Entry],
    ) -> std::collections::BTreeMap<NaiveDate, Vec<&'a Entry>> {
        let query = self.text.trim().to_lowercase();
        let tag = self.tag.as_ref().map(|t| t.to_lowercase());
        let mut weeks = std::collections::BTreeMap::new();
        for entry in entries {
            if self.from.is_some_and(|d| entry.date < d)
                || self.through.is_some_and(|d| entry.date > d)
                || tag
                    .as_ref()
                    .is_some_and(|tag| !entry.tags.iter().any(|t| t.to_lowercase() == *tag))
            {
                continue;
            }
            if !query.is_empty()
                && !entry.body.to_lowercase().contains(&query)
                && !entry.tags.iter().any(|t| t.to_lowercase().contains(&query))
            {
                continue;
            }
            weeks
                .entry(monday(entry.date))
                .or_insert_with(Vec::new)
                .push(entry);
        }
        for week in weeks.values_mut() {
            week.sort_by_key(|e| std::cmp::Reverse((e.date, e.created_at, e.id)));
        }
        weeks
    }
}
