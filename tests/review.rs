use chrono::NaiveDate;
use worklog::{Entry, Filter};

fn date(input: &str) -> NaiveDate {
    input.parse().unwrap()
}

fn entry(day: &str, time: &str, text: &str, tag: &str) -> Entry {
    let mut entry = Entry::new(text.into(), Some(date(day)), vec![tag.into()]).unwrap();
    entry.created_at = format!("2026-01-08T{time}:00+01:00").parse().unwrap();
    entry
}

#[test]
fn work_weeks_cross_years_and_sort_by_day_then_capture_time() {
    let entries = [
        entry("2025-12-31", "14:00", "Late note", "planning"),
        entry("2026-01-04", "09:00", "Sunday", "design"),
        entry("2026-01-05", "10:00", "Monday", "design"),
        entry("2026-01-04", "11:00", "Later Sunday", "planning"),
    ];
    let weeks = Filter::default().weeks(&entries);
    assert_eq!(weeks.len(), 2);
    assert_eq!(
        weeks[&date("2025-12-29")],
        [&entries[3], &entries[1], &entries[0]]
    );
    assert_eq!(weeks[&date("2026-01-05")], [&entries[2]]);
}

#[test]
fn search_combines_substrings_exact_tag_and_inclusive_work_dates() {
    let entries = [
        entry("2025-12-29", "09:00", "One\nCafé", "UX"),
        entry("2026-01-05", "09:00", "Café", "ux"),
        entry("2026-01-05", "10:00", "Café", "ux-research"),
        entry("2026-01-04", "09:00", "Other", "ux"),
        entry("2026-01-06", "09:00", "Café", "ux"),
        entry("2025-12-28", "09:00", "Café", "ux"),
    ];
    let filter = Filter {
        text: " AFÉ ".into(),
        tag: Some("ux".into()),
        from: Some(date("2025-12-29")),
        through: Some(date("2026-01-05")),
    };
    let weeks = filter.weeks(&entries);
    assert_eq!(
        weeks.into_values().flatten().collect::<Vec<_>>(),
        [&entries[0], &entries[1]]
    );
    let by_tag = Filter {
        text: "research".into(),
        ..Default::default()
    };
    assert_eq!(by_tag.weeks(&entries)[&date("2026-01-05")], [&entries[2]]);
}
