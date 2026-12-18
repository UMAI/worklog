//! A read-only journal for trying the views without opening the real store.
use chrono::{DateTime, Days, NaiveDate, Utc};
use worklog::{Entry, Scan, monday};

pub fn sample(today: NaiveDate, size: Option<usize>) -> Scan {
    let mut scan = Scan::default();
    let mut add = |date: NaiveDate, captured: NaiveDate, hour, minute, tags: &str, body: &str| {
        let mut entry = Entry::new(
            body.into(),
            Some(date),
            tags.split_whitespace().map(str::to_owned).collect(),
        )
        .unwrap();
        entry.created_at = DateTime::<Utc>::from_naive_utc_and_offset(
            captured.and_hms_opt(hour, minute, 0).unwrap(),
            Utc,
        )
        .fixed_offset();
        scan.entries.push(entry);
    };
    add(
        today,
        today,
        15,
        42,
        "atlas performance highlight",
        "Cut dashboard load time by **40%**\n- Moved `load_activity()` off the critical path.\n- First chart now paints in ~~2.0 s~~ **1.2 s** on the same connection.\n- Checked the [paint timing guide](https://developer.mozilla.org/en-US/docs/Web/API/PerformancePaintTiming).",
    );
    add(
        today,
        today,
        11,
        20,
        "design atlas",
        concat!(
            "Walked through the new filters with Maya\n",
            "1. Add a **Reset filters** button.\n",
            "   - Clear the selected tags and search text.\n",
            "   - Restore the *last 30 days* as the date range.\n",
            "2. Keep the current date range when switching teams.",
        ),
    );
    add(today, today, 9, 8, "ci", "Fixed the flaky timezone test");
    add(
        today - Days::new(1),
        today,
        8,
        35,
        "atlas",
        "Shipped the activity export\nEnabled CSV downloads for all teams after the pilot.",
    );
    let week = monday(today);
    for (i, (days, tags, body)) in [
        (1, "mentoring", "Paired with Sam on their first release\nUpdated the checklist with the rollback steps we used."),
        (1, "atlas", "Added a comparison view for weekly activity"),
        (2, "infra highlight", "Finished the database migration\nAll twelve tenants are on the new cluster. No downtime during the cutover."),
        (2, "planning", "Prioritized the remaining launch issues"),
        (4, "atlas research", "Interviewed three dashboard users\nTwo people exported the report just to compare adjacent weeks."),
        (5, "ci", "Switched the Linux build to a shared cache"),
    ].into_iter().enumerate() {
        let day = today - Days::new(days);
        let hour = 16 - (i as u32 % 2) * 6;
        add(day, day, hour, 15, tags, body);
    }
    for (weeks_ago, tags, title, note) in [
        (
            1,
            "atlas design",
            "Prototyped saved views",
            "Tested the shortcut with the support team and simplified the menu.",
        ),
        (
            2,
            "infra",
            "Rehearsed the database cutover",
            "Restored a snapshot and timed each step in staging.",
        ),
        (
            3,
            "atlas",
            "Set a performance baseline for Atlas",
            "Recorded traces on a slow connection and shared the results.",
        ),
        (
            4,
            "ci highlight",
            "Halved the build queue",
            "Moved integration jobs onto dedicated runners.",
        ),
        (
            5,
            "search",
            "Added prefix search for customers",
            "Checked ranking against a week of anonymized queries.",
        ),
        (
            6,
            "research",
            "Collected feedback on account search",
            "Support needs a way to find accounts by their previous name.",
        ),
        (
            7,
            "onboarding",
            "Wrote a first-day guide",
            "Added a small example project and a walkthrough.",
        ),
        (
            8,
            "design",
            "Reviewed the navigation changes",
            "Grouped team settings together and moved billing out of the way.",
        ),
        (
            12,
            "lighthouse highlight",
            "Shipped Lighthouse to all teams",
            "Replaced the old reporting pipeline and retired the nightly import.",
        ),
        (
            16,
            "lighthouse",
            "Built the Lighthouse beta",
            "Invited six teams to test the first reports.",
        ),
        (
            24,
            "infra",
            "Tested the disaster recovery runbook",
            "Recovered a staging cluster from last night's backups.",
        ),
        (
            40,
            "planning",
            "Mapped dependencies for the quarter",
            "Flagged two projects that need the data team.",
        ),
        (
            52,
            "mentoring",
            "Hosted a debugging workshop",
            "Walked through a production incident from the first alert to the fix.",
        ),
    ] {
        let start = week - Days::new(weeks_ago * 7);
        let friday = start + Days::new(4);
        add(friday, friday, 16, 10, tags, &format!("{title}\n{note}"));
        add(
            start,
            start,
            10,
            25,
            "planning",
            &format!(
                "Planned the week with the {} team",
                tags.split_whitespace().next().unwrap()
            ),
        );
    }
    if let Some(n) = size {
        // Repeat the same mix of Markdown and tags in non-overlapping 53-week blocks.
        let block = scan.entries.len();
        scan.entries.truncate(n);
        for i in block..n {
            let original = &scan.entries[i % block];
            let offset = Days::new((i / block) as u64 * 53 * 7);
            scan.entries.push(Entry {
                id: uuid::Uuid::new_v4(),
                date: original.date - offset,
                created_at: original.created_at - offset,
                tags: original.tags.clone(),
                body: original.body.clone(),
            });
        }
    }
    scan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_demo_preserves_work_dates_relative_to_capture() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let sample = sample(today, Some(500));
        assert_eq!(sample.entries.len(), 500);
        let mut ids = std::collections::HashSet::new();
        for entry in &sample.entries {
            assert!(ids.insert(entry.id));
        }
        let offset = Days::new(371);
        for (original, copy) in sample.entries.iter().zip(sample.entries.iter().skip(36)) {
            assert_eq!(original.date - offset, copy.date);
            assert_eq!(original.created_at - offset, copy.created_at);
        }
    }
}
