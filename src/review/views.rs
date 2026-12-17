use super::*;
use chrono::Datelike;
use gtk::pango::{EllipsizeMode, WrapMode};
use std::collections::HashSet;
use uuid::Uuid;
use worklog::Entry;

type Weeks<'a> = BTreeMap<NaiveDate, Vec<&'a Entry>>;

pub fn count(n: usize) -> String {
    if n == 1 {
        "1 entry".into()
    } else {
        format!("{n} entries")
    }
}

fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}

pub fn empty(title: &str, message: &str) -> gtk::Box {
    let pane = column("empty", 6);
    pane.set_hexpand(true);
    pane.set_halign(gtk::Align::Center);
    pane.set_valign(gtk::Align::Center);
    for line in [label(title, "headline"), label(message, "muted")] {
        line.set_halign(gtk::Align::Center);
        pane.append(&line);
    }
    pane
}

fn paragraph(block: markdown::Block) -> gtk::Box {
    let line = row("paragraph", 7);
    line.set_margin_start(20 * block.depth.min(8) as i32);
    if let Some(marker) = block.marker {
        let marker = label(&marker, "marker");
        marker.set_valign(gtk::Align::Start);
        marker.set_xalign(1.);
        line.append(&marker);
    }
    let content = label("", if block.title { "headline" } else { "body" });
    content.set_markup(&block.markup);
    content.set_wrap(true);
    content.set_wrap_mode(WrapMode::WordChar);
    content.set_selectable(true);
    content.set_hexpand(true);
    line.append(&content);
    line
}

fn capture_time(entry: &Entry) -> gtk::Widget {
    let captured = entry.created_at;
    // Compare calendar dates in the original capture offset, even after travel.
    if entry.date == captured.date_naive() {
        return label(&captured.format("%H:%M").to_string(), "clock").upcast();
    }

    let icon = gtk::Image::from_icon_name("x-office-calendar-symbolic");
    let tooltip = captured
        .format("Captured %-d %B %Y at %H:%M:%S (UTC%:z)")
        .to_string();
    icon.set_tooltip_text(Some(&tooltip));
    icon.update_property(&[gtk::accessible::Property::Label(&tooltip)]);
    icon.upcast()
}

fn heading(day: NaiveDate, number: &gtk::Label) -> gtk::Box {
    let header = row("day", 10);
    header.append(&label(
        &day.format("%A, %-d %B %Y").to_string(),
        "day-title",
    ));
    if day == today() {
        header.append(&label("TODAY", "badge"));
    }
    let line = gtk::Separator::new(gtk::Orientation::Horizontal);
    line.set_hexpand(true);
    line.set_valign(gtk::Align::Center);
    header.append(&line);
    header.append(number);
    header
}

impl Review {
    fn article(self: &Rc<Self>, entry: &Entry) -> gtk::Box {
        let article = column("article", 6);
        article.set_hexpand(true);
        for block in markdown::render(&entry.body) {
            article.append(&paragraph(block));
        }
        if !entry.tags.is_empty() {
            let tags = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .halign(gtk::Align::Start)
                .min_children_per_line(entry.tags.len().min(4) as u32)
                .column_spacing(4)
                .row_spacing(4)
                .max_children_per_line(24)
                .build();
            for tag in &entry.tags {
                let button = gtk::Button::new();
                button.set_halign(gtk::Align::Start);
                button.add_css_class("tag");
                let title = label(tag, "tag-name");
                title.set_max_width_chars(24);
                title.set_ellipsize(EllipsizeMode::End);
                button.set_child(Some(&title));
                button.set_tooltip_text(Some(&format!("Filter by {tag}")));
                let tag = tag.clone();
                self.click(&button, move |ui| {
                    ui.filter.borrow_mut().tag = Some(tag.clone());
                    ui.render();
                });
                tags.insert(&button, -1);
            }
            article.append(&tags);
        }
        article
    }

    pub(super) fn feed(self: &Rc<Self>, weeks: &Weeks, date: NaiveDate) -> Timeline {
        let sidebar = self.sidebar(weeks);
        let visible = self.sidebar_toggle.is_active();
        sidebar.pane.set_visible(visible);
        let overlay = gtk::Overlay::new();
        overlay.add_css_class("timeline");
        if visible {
            overlay.add_css_class("with-sidebar");
        }
        overlay.set_hexpand(true);
        let list = gtk::ListBox::new();
        list.add_css_class("feed");
        list.set_selection_mode(gtk::SelectionMode::None);
        let scroller = scroll(&list);
        overlay.set_child(Some(&scroller));
        self.content.append(&overlay);
        let mut days = Vec::new();
        for entries in weeks.values().rev() {
            if entries.is_empty() {
                let placeholder = Day::new(&list, date);
                placeholder.section.append(&empty(
                    "No entries this week",
                    "Saved entries will appear here.",
                ));
                days.push(placeholder);
            }
            for group in entries.chunk_by(|x, y| x.date == y.date) {
                let mut day = Day::new(&list, group[0].date);
                for entry in group {
                    let line = row("line", 0);
                    let time = row("time", 0);
                    time.set_valign(gtk::Align::Start);
                    time.append(&capture_time(entry));
                    line.append(&time);
                    let rail = column("rail", 0);
                    rail.append(&column("dot", 0));
                    line.append(&rail);
                    line.append(&self.article(entry));
                    day.section.append(&line);
                    day.lines.push((entry.id, line));
                }
                days.push(day);
            }
        }
        // Keep the current day visible while its entries scroll under the heading.
        let pinned = column("pinned", 0);
        pinned.set_can_target(false);
        pinned.set_valign(gtk::Align::Start);
        overlay.add_overlay(&pinned);
        let adj = scroller.vadjustment();
        let ui = Rc::downgrade(self);
        adj.connect_value_changed(move |a| {
            let Some(ui) = ui.upgrade() else { return };
            let timeline = ui.timeline.borrow();
            let Some(timeline) = timeline.as_ref() else {
                return;
            };
            let Some(top) = timeline.list.row_at_y(a.value().round() as i32) else {
                return;
            };
            let index = top.index() as usize;
            if !top.is_visible() || timeline.current.replace(Some(index)) == Some(index) {
                return;
            }
            let day = &timeline.days[index];
            clear(&timeline.pinned);
            let number = label(&day.number.text(), "muted");
            timeline.pinned.append(&heading(day.date, &number));
            ui.show_week(monday(day.date));
        });
        let no_matches = empty("No matches", "Try another search or clear the filters.");
        self.content.append(&no_matches);
        Timeline {
            date,
            sidebar,
            overlay,
            scroller,
            list,
            days,
            pinned,
            no_matches,
            current: Cell::new(None),
            starts: RefCell::default(),
            pending: Cell::new(None),
        }
    }

    fn sidebar(self: &Rc<Self>, weeks: &Weeks) -> Sidebar {
        let sidebar = column("weeks", 0);
        sidebar.append(&label("JOURNAL", "section-title"));
        let pane = scroll(&sidebar);
        pane.set_hexpand(false);
        pane.set_width_request(244);
        pane.add_css_class("week-pane");
        self.content.append(&pane);
        let mut nav = Sidebar {
            pane,
            buttons: BTreeMap::new(),
            years: BTreeMap::new(),
            months: BTreeMap::new(),
        };
        let mut parent = sidebar.clone();
        let mut year = sidebar.clone();
        let mut last: Option<NaiveDate> = None;
        for &week in weeks.keys().rev() {
            if last.is_none_or(|d| d.year() != week.year()) {
                let (expander, children) = branch(&sidebar, &week.year().to_string(), "year");
                nav.years.insert(week.year(), expander);
                year = children;
            }
            if last.is_none_or(|d| (d.year(), d.month()) != (week.year(), week.month())) {
                let (expander, children) = branch(&year, &week.format("%B").to_string(), "month");
                nav.months.insert((week.year(), week.month()), expander);
                parent = children;
            }
            last = Some(week);
            let button = gtk::Button::new();
            button.add_css_class("week");
            let inner = row("week-inner", 6);
            let title = label(&range(week, false), "week-title");
            title.set_hexpand(true);
            inner.append(&title);
            let number = label("", "number");
            inner.append(&number);
            button.set_child(Some(&inner));
            self.click(&button, move |ui| ui.jump(week));
            let item = append_child(&parent, &button);
            nav.buttons.insert(
                week,
                WeekButton {
                    item,
                    button,
                    number,
                },
            );
        }
        nav
    }
}

struct Day {
    date: NaiveDate,
    row: gtk::ListBoxRow,
    section: gtk::Box,
    number: gtk::Label,
    lines: Vec<(Uuid, gtk::Box)>,
}

impl Day {
    fn new(list: &gtk::ListBox, date: NaiveDate) -> Self {
        let row = gtk::ListBoxRow::new();
        let section = column("day-group", 0);
        let number = label("", "muted");
        section.append(&heading(date, &number));
        row.set_child(Some(&section));
        list.append(&row);
        Self {
            date,
            row,
            section,
            number,
            lines: vec![],
        }
    }

    fn filter(&self, matches: &HashSet<Uuid>) -> bool {
        let mut n = 0;
        for (id, line) in &self.lines {
            let matched = matches.contains(id);
            line.set_visible(matched);
            n += usize::from(matched);
        }
        let text = count(n);
        if self.number.text() != text {
            self.number.set_text(&text);
        }
        // A day with no lines is the placeholder for the empty current week.
        n > 0 || self.lines.is_empty()
    }
}

struct WeekButton {
    item: gtk::Box,
    button: gtk::Button,
    number: gtk::Label,
}

struct Sidebar {
    pane: gtk::ScrolledWindow,
    buttons: BTreeMap<NaiveDate, WeekButton>,
    years: BTreeMap<i32, gtk::Expander>,
    months: BTreeMap<(i32, u32), gtk::Expander>,
}

impl Sidebar {
    fn filter(&self, weeks: &Weeks) {
        let mut months = HashSet::new();
        let mut years = HashSet::new();
        for (&week, node) in &self.buttons {
            node.button.remove_css_class("selected");
            node.item.set_visible(weeks.contains_key(&week));
            if let Some(entries) = weeks.get(&week) {
                let n = entries.len().to_string();
                if node.number.text() != n {
                    node.number.set_text(&n);
                    node.button.set_tooltip_text(Some(&format!(
                        "{} · {}",
                        range(week, true),
                        count(entries.len())
                    )));
                }
                years.insert(week.year());
                months.insert((week.year(), week.month()));
            }
        }
        for (key, branch) in &self.months {
            // Hide the connector along with the month.
            branch.parent().unwrap().set_visible(months.contains(key));
        }
        for (key, branch) in &self.years {
            branch.set_visible(years.contains(key));
        }
    }

    fn select(&self, week: NaiveDate) {
        let button = &self.buttons[&week].button;
        button.add_css_class("selected");
        self.years[&week.year()].set_expanded(true);
        self.months[&(week.year(), week.month())].set_expanded(true);
        reveal(&self.pane, button);
    }
}

pub(super) struct Timeline {
    sidebar: Sidebar,
    overlay: gtk::Overlay,
    scroller: gtk::ScrolledWindow,
    list: gtk::ListBox,
    pub date: NaiveDate,
    days: Vec<Day>,
    pinned: gtk::Box,
    no_matches: gtk::Box,
    current: Cell<Option<usize>>,
    starts: RefCell<BTreeMap<NaiveDate, gtk::ListBoxRow>>,
    pending: Cell<Option<gtk::TickCallbackId>>,
}

impl Timeline {
    pub fn filter(&self, weeks: &Weeks, sidebar: bool, selected: NaiveDate) {
        self.cancel_position();
        clear(&self.pinned);
        self.current.set(None);
        self.overlay.set_visible(!weeks.is_empty());
        self.no_matches.set_visible(weeks.is_empty());
        self.sidebar.pane.set_visible(sidebar && !weeks.is_empty());
        self.sidebar.filter(weeks);

        let matches: HashSet<_> = weeks.values().flatten().map(|e| e.id).collect();
        let mut starts = BTreeMap::new();
        for day in &self.days {
            let week = monday(day.date);
            // Skip entire weeks without disturbing the layout of their children.
            let show = weeks.contains_key(&week) && day.filter(&matches);
            day.row.set_visible(show);
            if show {
                starts.entry(week).or_insert_with(|| day.row.clone());
            }
        }
        self.starts.replace(starts);
        if !weeks.is_empty() {
            if sidebar {
                self.sidebar.select(selected);
            }
            self.jump(selected);
        }
    }

    pub fn select(&self, previous: NaiveDate, week: NaiveDate) {
        self.sidebar.buttons[&previous]
            .button
            .remove_css_class("selected");
        if self.sidebar.pane.is_visible() {
            self.sidebar.select(week);
        }
    }

    pub fn jump(&self, week: NaiveDate) {
        let row = self.starts.borrow()[&week].clone();
        self.position(row.upcast(), 0.);
    }

    pub fn set_sidebar(&self, visible: bool, week: NaiveDate) {
        // Anchor to the entry being read. Earlier entries can wrap to a
        // different number of lines when the available width changes.
        let y = self.scroller.vadjustment().value() as f32;
        if let Some(row) = self.list.row_at_y(y.round() as i32) {
            let mut anchor: gtk::Widget = row.clone().upcast();
            let mut child = row.child().and_then(|section| section.first_child());
            while let Some(widget) = child {
                if !widget.is_visible() {
                    child = widget.next_sibling();
                    continue;
                }
                if widget.compute_bounds(&self.list).unwrap().y() > y {
                    break;
                }
                child = widget.next_sibling();
                anchor = widget;
            }
            let offset = y - anchor.compute_bounds(&self.list).unwrap().y();
            self.position(anchor, offset);
        }
        self.sidebar.pane.set_visible(visible);
        if visible {
            self.overlay.add_css_class("with-sidebar");
            self.sidebar.select(week);
        } else {
            self.overlay.remove_css_class("with-sidebar");
        }
    }

    fn cancel_position(&self) {
        if let Some(tick) = self.pending.take() {
            tick.remove();
        }
    }

    fn position(&self, anchor: gtk::Widget, offset: f32) {
        self.cancel_position();
        let list = self.list.clone();
        let last = self.starts.borrow().values().next().unwrap().clone();
        // Wait for the width change and reserve enough space to put even
        // a short final week at the top of the viewport.
        let first = Cell::new(true);
        let tick = self.scroller.add_tick_callback(move |pane, _| {
            if first.replace(false) || last.height() == 0 {
                return glib::ControlFlow::Continue;
            }
            let adj = pane.vadjustment();
            let top = last.compute_bounds(&list).unwrap().y() as i32;
            let spare = (adj.page_size() as i32 - (list.height() - top)).max(0);
            if list.margin_bottom() != spare {
                list.set_margin_bottom(spare);
                return glib::ControlFlow::Continue;
            }
            let bounds = anchor.compute_bounds(&list).unwrap();
            adj.set_value((bounds.y() + offset.min(bounds.height() - 1.)).into());
            glib::ControlFlow::Break
        });
        self.pending.set(Some(tick));
    }
}

// Keep each connector beside its entire subtree. Its vertical line follows
// the expanded height, while the horizontal part aligns to the first row.
fn append_child(parent: &gtk::Box, child: &impl IsA<gtk::Widget>) -> gtk::Box {
    let item = row("tree-item", 0);
    let wire = column("wire", 0);
    wire.append(&column("elbow", 0));
    item.append(&wire);
    child.set_hexpand(true);
    item.append(child);
    parent.append(&item);
    item
}

fn branch(container: &gtk::Box, name: &str, level: &str) -> (gtk::Expander, gtk::Box) {
    let branch = gtk::Expander::new(None);
    branch.add_css_class("tree-node");
    branch.update_property(&[gtk::accessible::Property::Label(name)]);
    let title = label(name, level);
    title.set_hexpand(true);
    branch.set_label_widget(Some(&title));
    let nested = column("branch", 0);
    branch.set_child(Some(&nested));
    if level == "year" {
        container.append(&branch);
    } else {
        append_child(container, &branch);
    }
    (branch, nested)
}

// Scroll after GTK has allocated the rows and applied the viewport size.
fn reveal(pane: &gtk::ScrolledWindow, selected: &gtk::Button) {
    let selected = selected.clone();
    pane.add_tick_callback(move |pane, _| {
        if !selected.is_mapped() {
            return glib::ControlFlow::Break;
        }
        if selected.height() == 0 {
            return glib::ControlFlow::Continue;
        }
        let viewport = pane.child().and_downcast::<gtk::Viewport>().unwrap();
        if let Some(bounds) = selected.compute_bounds(&viewport.child().unwrap()) {
            let y = f64::from(bounds.y());
            let adj = pane.vadjustment();
            adj.clamp_page(y, y + f64::from(bounds.height()) + 40.);
        }
        glib::ControlFlow::Break
    });
}
