mod demo;
mod markdown;
mod views;

use crate::appearance::{style_window, worklog_mark};
use chrono::{Days, Local, NaiveDate};
use gtk::{gdk, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};
use worklog::{Filter, Scan, Store, monday};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Journal,
    Demo(Option<usize>),
}

impl Source {
    pub fn parse(args: &[&str]) -> Option<Self> {
        match args {
            [] => Some(Self::Journal),
            ["--demo"] => Some(Self::Demo(None)),
            ["--demo", "--entries", n] | ["--entries", n, "--demo"] => {
                let n = n.parse().ok()?;
                (1..=100_000).contains(&n).then_some(Self::Demo(Some(n)))
            }
            _ => None,
        }
    }
}

pub fn run(source: Source) -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("dev.worklog.review")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| open(app, source));
    app.run_with_args(&["worklog"])
}

struct Review {
    source: Source,
    data: RefCell<Scan>,
    filter: RefCell<Filter>,
    sidebar_toggle: gtk::ToggleButton,
    timeline: RefCell<Option<views::Timeline>>,
    week: Cell<NaiveDate>,
    weeks: RefCell<Vec<NaiveDate>>,
    search: gtk::SearchEntry,
    range: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    summary: gtk::Box,
    content: gtk::Box,
}

fn row(class: &str, spacing: i32) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, spacing);
    b.add_css_class(class);
    b
}

fn column(class: &str, spacing: i32) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, spacing);
    b.add_css_class(class);
    b
}

fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.);
    l.add_css_class(class);
    l
}

fn clear(b: &gtk::Box) {
    while let Some(w) = b.first_child() {
        b.remove(&w);
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn range(start: NaiveDate, year: bool) -> String {
    use chrono::Datelike;
    let end = start + Days::new(6);
    let first = if year && start.year() != end.year() {
        "%-d %b %Y"
    } else if start.month() != end.month() {
        "%-d %b"
    } else {
        "%-d"
    };
    let last = if year { "%-d %b %Y" } else { "%-d %b" };
    format!("{} – {}", start.format(first), end.format(last))
}

fn open(app: &gtk::Application, source: Source) {
    let demo = matches!(source, Source::Demo(_));
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(if demo {
            "Worklog · Demo"
        } else {
            "Worklog · Review"
        })
        .default_width(1100)
        .default_height(748)
        .build();
    let ui = Rc::new(Review {
        source,
        data: RefCell::default(),
        filter: RefCell::default(),
        sidebar_toggle: gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .active(true)
            .tooltip_text("Toggle journal sidebar (Ctrl+B)")
            .build(),
        timeline: RefCell::default(),
        week: Cell::new(monday(today())),
        weeks: RefCell::default(),
        search: gtk::SearchEntry::builder()
            .placeholder_text("Search all entries")
            .search_delay(140)
            .build(),
        range: label("", "range"),
        previous: gtk::Button::from_icon_name("go-previous-symbolic"),
        next: gtk::Button::from_icon_name("go-next-symbolic"),
        summary: row("summary", 12),
        content: row("content", 0),
    });
    let header = gtk::HeaderBar::new();
    window.set_titlebar(Some(&header));
    let brand = row("brand", 9);
    brand.set_valign(gtk::Align::Center);
    brand.append(&worklog_mark());
    brand.append(&label("Worklog", "brand-name"));
    if demo {
        brand.append(&label("DEMO", "badge"));
    }
    style_window(&window, &brand, include_str!("review.css"));
    header.pack_start(&brand);
    // The brand already names the window. Keep the center free for dragging.
    header.set_title_widget(Some(&gtk::Label::new(None)));
    if !demo {
        let reload = gtk::Button::from_icon_name("view-refresh-symbolic");
        reload.set_tooltip_text(Some("Reload entries (Ctrl+R)"));
        ui.click(&reload, Review::reload);
        header.pack_end(&reload);
    }

    let root = column("review", 0);
    window.set_child(Some(&root));
    let bar = row("toolbar", 8);
    root.append(&bar);
    ui.sidebar_toggle.add_css_class("sidebar-toggle");
    ui.sidebar_toggle.set_valign(gtk::Align::Center);
    ui.sidebar_toggle.connect_toggled(glib::clone!(
        #[weak]
        ui,
        move |button| {
            if let Some(timeline) = ui.timeline.borrow().as_ref() {
                timeline.set_sidebar(button.is_active(), ui.week.get());
            }
        }
    ));
    bar.append(&ui.sidebar_toggle);
    ui.previous
        .set_tooltip_text(Some("Previous week with entries"));
    ui.next.set_tooltip_text(Some("Next week with entries"));
    ui.click(&ui.previous, |ui| ui.step(false));
    ui.click(&ui.next, |ui| ui.step(true));
    let now = gtk::Button::with_label("Today");
    now.add_css_class("today");
    ui.click(&now, |ui| {
        let date = today();
        let week = monday(date);
        let unfiltered = *ui.filter.borrow() == Filter::default();
        if unfiltered
            && ui
                .timeline
                .borrow()
                .as_ref()
                .is_some_and(|t| t.date == date)
        {
            // Clear any keystrokes still waiting for the search delay.
            ui.search.set_text("");
            ui.jump(week);
        } else {
            ui.week.set(week);
            ui.reset();
        }
    });
    bar.append(&ui.previous);
    bar.append(&ui.next);
    bar.append(&now);
    ui.range.set_hexpand(true);
    bar.append(&ui.range);
    bar.append(&ui.search);
    let filters = gtk::MenuButton::builder().label("Filters").build();
    let popup = gtk::Popover::new();
    filters.set_popover(Some(&popup));
    popup.connect_show(glib::clone!(
        #[weak]
        ui,
        move |p| ui.filter_panel(p)
    ));
    bar.append(&filters);
    root.append(&ui.summary);
    ui.content.set_vexpand(true);
    root.append(&ui.content);
    ui.search.connect_search_changed(glib::clone!(
        #[weak]
        ui,
        move |s| {
            let text = s.text().to_string();
            if ui.filter.borrow().text != text {
                ui.filter.borrow_mut().text = text;
                ui.render();
            }
        }
    ));
    ui.reload();
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            match key {
                gdk::Key::f => {
                    ui.search.grab_focus();
                }
                gdk::Key::r => ui.reload(),
                gdk::Key::b if ui.sidebar_toggle.is_sensitive() => {
                    ui.sidebar_toggle.set_active(!ui.sidebar_toggle.is_active());
                }
                _ => return glib::Propagation::Proceed,
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    window.present();
}

impl Review {
    fn click(self: &Rc<Self>, button: &gtk::Button, action: impl Fn(&Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                action(&ui);
            }
        });
    }

    fn reload(self: &Rc<Self>) {
        let scan = match self.source {
            Source::Journal => Store::new(worklog::directory()).scan(),
            Source::Demo(size) => demo::sample(today(), size),
        };
        for error in &scan.issues {
            eprintln!("{error:#}");
        }
        self.timeline.take();
        clear(&self.content);
        self.data.replace(scan);
        self.render();
    }

    fn reset(self: &Rc<Self>) {
        self.filter.replace(Filter::default());
        self.search.set_text("");
        self.render();
    }

    fn step(self: &Rc<Self>, forward: bool) {
        let current = self.week.get();
        let weeks = self.weeks.borrow();
        let target = if forward {
            weeks.iter().find(|&&w| w > current)
        } else {
            weeks.iter().rev().find(|&&w| w < current)
        }
        .copied();
        drop(weeks);
        if let Some(week) = target {
            self.jump(week);
        }
    }

    fn jump(&self, week: NaiveDate) {
        if let Some(timeline) = self.timeline.borrow().as_ref() {
            timeline.jump(week);
        }
    }

    fn show_week(&self, week: NaiveDate) {
        let previous = self.week.replace(week);
        if previous != week
            && let Some(timeline) = self.timeline.borrow().as_ref()
        {
            timeline.select(previous, week);
        }
        self.range.set_text(&range(week, true));
        let weeks = self.weeks.borrow();
        self.previous
            .set_sensitive(weeks.first().is_some_and(|&w| w < week));
        self.next
            .set_sensitive(weeks.last().is_some_and(|&w| w > week));
    }

    fn render(self: &Rc<Self>) {
        let date = today();
        clear(&self.summary);
        let filter = self.filter.borrow();
        let scan = self.data.borrow();
        let mut weeks = filter.weeks(&scan.entries);
        let mut terms = vec![];
        if !filter.text.trim().is_empty() {
            terms.push(format!("“{}”", filter.text.trim()));
        }
        if let Some(tag) = &filter.tag {
            terms.push(format!("#{tag}"));
        }
        if let Some(d) = filter.from {
            terms.push(format!("From {d}"));
        }
        if let Some(d) = filter.through {
            terms.push(format!("Through {d}"));
        }
        if terms.is_empty() {
            weeks.entry(monday(date)).or_default();
        } else {
            let count = weeks.values().map(Vec::len).sum::<usize>();
            let matches = label(
                &format!(
                    "{} across all weeks    ·    {}",
                    views::count(count),
                    terms.join("    ·    ")
                ),
                "results",
            );
            matches.set_ellipsize(gtk::pango::EllipsizeMode::End);
            matches.set_hexpand(true);
            self.summary.append(&matches);
            let reset = gtk::Button::with_label("Clear filters");
            self.click(&reset, Review::reset);
            self.summary.append(&reset);
        }
        if !scan.issues.is_empty() {
            let warning = label(&format!("Read errors: {}", scan.issues.len()), "error");
            warning.set_tooltip_text(Some(
                &scan
                    .issues
                    .iter()
                    .take(5)
                    .map(|e| format!("{e:#}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ));
            self.summary.append(&warning);
        }
        self.summary
            .set_visible(self.summary.first_child().is_some());
        self.weeks.replace(weeks.keys().copied().collect());
        if !weeks.contains_key(&self.week.get())
            && let Some(&latest) = weeks.keys().next_back()
        {
            self.week.set(latest);
        }
        self.sidebar_toggle
            .set_sensitive(!scan.entries.is_empty() && !weeks.is_empty());
        if scan.entries.is_empty() {
            self.show_week(self.week.get());
            if self.content.first_child().is_none() {
                self.empty_journal(&scan);
            }
            return;
        }

        // Rebuild only after a reload or a change of date (Today badge/placeholder).
        if self
            .timeline
            .borrow()
            .as_ref()
            .is_none_or(|t| t.date != date)
        {
            self.timeline.take();
            clear(&self.content);
            let timeline = if terms.is_empty() {
                self.timeline(&weeks, date)
            } else {
                let mut all = Filter::default().weeks(&scan.entries);
                all.entry(monday(date)).or_default();
                self.timeline(&all, date)
            };
            self.timeline.replace(Some(timeline));
        }
        let timeline = self.timeline.borrow();
        let timeline = timeline.as_ref().unwrap();
        let week = self.week.get();
        timeline.filter(&weeks, self.sidebar_toggle.is_active(), week);
        self.show_week(week);
        if weeks.is_empty() {
            self.range.set_text("All weeks");
        }
    }

    fn empty_journal(&self, scan: &Scan) {
        let folder = worklog::directory().join("entries");
        let title = if scan.issues.is_empty() {
            "No saved entries"
        } else {
            "No readable entries"
        };
        let pane = views::empty(title, "Looking for Markdown files in");
        let path = label(&folder.display().to_string(), "journal-path");
        path.set_selectable(true);
        path.set_wrap(true);
        path.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        path.set_justify(gtk::Justification::Center);
        path.set_tooltip_text(Some("Set WORKLOG_ROOT to change the journal folder."));
        pane.append(&path);
        self.content.append(&pane);
    }

    fn filter_panel(self: &Rc<Self>, popup: &gtk::Popover) {
        let panel = column("filters", 9);
        let filter = self.filter.borrow();
        let mut tags = BTreeMap::new();
        for tag in self.data.borrow().entries.iter().flat_map(|e| &e.tags) {
            tags.entry(tag.to_lowercase())
                .or_insert_with(|| tag.clone());
        }
        let tags: Vec<_> = tags.into_values().collect();
        let options: Vec<_> = std::iter::once("All tags")
            .chain(tags.iter().map(String::as_str))
            .collect();
        let picker = gtk::DropDown::from_strings(&options);
        picker.set_enable_search(true);
        if let Some(active) = &filter.tag
            && let Some(pos) = tags
                .iter()
                .position(|t| t.to_lowercase() == active.to_lowercase())
        {
            picker.set_selected(pos as u32 + 1);
        }
        panel.append(&label("Tag", "field"));
        panel.append(&picker);
        let date = |title, value: Option<NaiveDate>| {
            let input = gtk::Entry::builder().placeholder_text("YYYY-MM-DD").build();
            if let Some(d) = value {
                input.set_text(&d.to_string());
            }
            panel.append(&label(title, "field"));
            panel.append(&input);
            input
        };
        let start = date("From", filter.from);
        let end = date("Through", filter.through);
        let error = label("", "error");
        error.set_visible(false);
        panel.append(&error);
        let apply = gtk::Button::with_label("Apply filters");
        apply.add_css_class("primary");
        panel.append(&apply);
        let popover = popup.downgrade();
        self.click(&apply, move |ui| {
            let parse = |entry: &gtk::Entry| {
                let text = entry.text();
                let text = text.trim();
                (!text.is_empty())
                    .then(|| text.parse::<NaiveDate>())
                    .transpose()
            };
            let (Ok(from), Ok(through)) = (parse(&start), parse(&end)) else {
                error.set_text("Use YYYY-MM-DD.");
                error.set_visible(true);
                return;
            };
            if let (Some(a), Some(b)) = (from, through)
                && a > b
            {
                error.set_text("Start must precede end.");
                error.set_visible(true);
                return;
            }
            let tag = picker
                .selected()
                .checked_sub(1)
                .and_then(|i| tags.get(i as usize).cloned());
            ui.filter.replace(Filter {
                text: ui.search.text().into(),
                tag,
                from,
                through,
            });
            if let Some(p) = popover.upgrade() {
                p.popdown();
            }
            ui.render();
        });
        popup.set_child(Some(&panel));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_uses_the_journal_unless_demo_is_requested() {
        assert_eq!(Source::parse(&[]), Some(Source::Journal));
        assert_eq!(Source::parse(&["--demo"]), Some(Source::Demo(None)));
        for args in [
            ["--demo", "--entries", "5000"],
            ["--entries", "5000", "--demo"],
        ] {
            assert_eq!(Source::parse(&args), Some(Source::Demo(Some(5000))));
        }
    }

    #[test]
    fn entry_count_requires_a_demo_and_a_valid_size() {
        for args in [
            &["--entries", "100"][..],
            &["--demo", "--entries"],
            &["--demo", "--entries", "0"],
            &["--demo", "--entries", "100001"],
            &["--demo", "--entries", "abc"],
        ] {
            assert!(Source::parse(args).is_none());
        }
    }
}
