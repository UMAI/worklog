use std::{collections::HashSet, fs, os::unix::fs::PermissionsExt, process::Command, thread};
use tempfile::tempdir;
use worklog::{Entry, Store};

#[test]
fn journal_paths_follow_the_environment() {
    let path = |dir: &str, data: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_worklog"))
            .arg("path")
            .env("HOME", "/home/test")
            .env("WORKLOG_DIR", dir)
            .env("XDG_DATA_HOME", data)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    assert_eq!(path("", ""), "/home/test/.local/share/worklog");
    assert_eq!(path("", "relative"), "/home/test/.local/share/worklog");
    assert_eq!(path("", "/data"), "/data/worklog");
    assert_eq!(path("/notes", "/data"), "/notes");
}

#[test]
fn round_trip_preserves_markdown_offsets_and_tag_strings() {
    let body = "\n  # Café ✅  \n\n---\n\n```\n  indented\n```\n";
    let tags = [
        " C# ",
        "#4312",
        "ops",
        "Ops",
        "ci: test",
        "true",
        "null",
        "2026-01-02",
        "1.0",
        "équipe",
        "Équipe",
        "",
    ];
    let entry = Entry::new(body.into(), None, tags.map(str::to_owned).into()).unwrap();
    assert_eq!(entry.date, entry.created_at.date_naive());
    let markdown = entry.to_markdown().unwrap();
    assert!(markdown.starts_with("---\nid: "));
    assert_eq!(Entry::from_markdown(&markdown).unwrap(), entry);
    assert_eq!(
        entry.tags,
        [
            "C#",
            "#4312",
            "ops",
            "ci: test",
            "true",
            "null",
            "2026-01-02",
            "1.0",
            "équipe"
        ]
    );
}

#[test]
fn external_markdown_can_have_extra_fields_crlf_and_no_separator_line() {
    let text = "---\nid: 31ff60fb-58bc-48f6-8a5e-e2c280987fb4\ncreated_at: 2027-01-04T09:15:30+01:00\ndate: 2026-12-31\nextra: keep me\ntags: [api, docs]\n---\nBody\n---\n";
    let entry = Entry::from_markdown(&text.replace('\n', "\r\n")).unwrap();
    assert_eq!(entry.body, "Body\r\n---\r\n");
    assert_eq!(entry.created_at.offset().local_minus_utc(), 3600);
    assert_eq!(entry.tags, ["api", "docs"]);
    assert!(Entry::from_markdown(&text.replace("12-31", "02-29")).is_err());
    assert!(Entry::from_markdown(&text.replace("31ff60fb", "wrong")).is_err());
    assert!(Entry::from_markdown("---\nid: x\n").is_err());
}

#[test]
fn save_uses_creation_year_and_reading_uses_frontmatter() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("journal");
    let store = Store::new(&dir);
    assert!(store.scan().entries.is_empty());
    assert!(store.add(" \n".into(), None, vec![]).is_err());
    assert!(!dir.exists());
    let date = "1999-12-31".parse().unwrap();
    let file = store.add("Backdated".into(), Some(date), vec![]).unwrap();
    let entry = Store::read(&file).unwrap();
    assert_eq!(entry.date, date);
    let entries = dir.join("entries");
    assert_eq!(
        file.parent().unwrap(),
        entries.join(entry.created_at.format("%Y").to_string())
    );
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
    let renamed = entries.join("renamed.md");
    fs::rename(&file, &renamed).unwrap();
    fs::write(entries.join("broken.md"), "broken").unwrap();
    fs::write(entries.join(".ignored.md"), "ignore").unwrap();
    fs::copy(&renamed, &file).unwrap();
    let scan = store.scan();
    assert_eq!(scan.entries, [entry]);
    assert_eq!(scan.issues.len(), 2);
    let errors = format!("{:?}", scan.issues);
    for path in [&file, &renamed, &entries.join("broken.md")] {
        assert!(errors.contains(path.to_str().unwrap()), "{errors}");
    }
    assert_eq!(
        fs::read_to_string(entries.join("broken.md")).unwrap(),
        "broken"
    );
}

#[test]
fn scan_only_considers_markdown_under_entries() {
    let tmp = tempdir().unwrap();
    let store = Store::new(tmp.path());
    let saved = store.add("Saved".into(), None, vec![]).unwrap();
    fs::write(tmp.path().join("README.md"), "Notes").unwrap();
    for folder in ["drafts", "attachments"] {
        let dir = tmp.path().join(folder);
        fs::create_dir(&dir).unwrap();
        fs::copy(&saved, dir.join("copy.md")).unwrap();
    }
    let scan = store.scan();
    assert!(scan.issues.is_empty());
    assert_eq!(scan.entries, [Store::read(&saved).unwrap()]);
}

#[test]
fn concurrent_saves_leave_complete_distinct_files() {
    let tmp = tempdir().unwrap();
    let store = Store::new(tmp.path());
    thread::scope(|s| {
        for _ in 0..16 {
            s.spawn(|| store.add("Same text".into(), None, vec![]).unwrap());
        }
    });
    let scan = store.scan();
    assert!(scan.issues.is_empty(), "{:?}", scan.issues);
    assert_eq!(
        scan.entries
            .iter()
            .map(|e| e.id)
            .collect::<HashSet<_>>()
            .len(),
        16
    );
    assert!(scan.entries.iter().all(|e| e.body == "Same text"));
}

#[test]
fn invalid_journal_location_reports_the_path_and_leaves_existing_file_alone() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("not-a-directory");
    fs::write(&path, "original").unwrap();
    let store = Store::new(&path);
    let error = store.add("hello".into(), None, Vec::new()).unwrap_err();
    assert!(error.to_string().contains("not-a-directory"));
    assert_eq!(store.scan().issues.len(), 1);
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
}
