use super::*;
use chrono::Datelike;
use gtk::pango::{EllipsizeMode, WrapMode};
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

fn heading(day: NaiveDate, n: usize) -> gtk::Box {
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
    header.append(&label(&count(n), "muted"));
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
                .column_spacing(6)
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

    pub(super) fn feed(self: &Rc<Self>, weeks: &Weeks) -> Timeline {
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
        let mut starts = BTreeMap::new();
        for (&week, entries) in weeks.iter().rev() {
            starts.insert(week, days.len() as i32);
            if entries.is_empty() {
                let placeholder = column("day-group", 0);
                placeholder.append(&heading(today(), 0));
                placeholder.append(&empty(
                    "No entries this week",
                    "Saved entries will appear here.",
                ));
                list.append(&placeholder);
                days.push((today(), 0));
            }
            for group in entries.chunk_by(|x, y| x.date == y.date) {
                let day = group[0].date;
                days.push((day, group.len()));
                let section = column("day-group", 0);
                section.append(&heading(day, group.len()));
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
                    section.append(&line);
                }
                list.append(&section);
            }
        }
        // Keep the current day visible while its entries scroll under the heading.
        let pinned = column("pinned", 0);
        pinned.set_can_target(false);
        pinned.set_valign(gtk::Align::Start);
        overlay.add_overlay(&pinned);
        let adj = scroller.vadjustment();
        let current = Cell::new(None);
        let ui = Rc::downgrade(self);
        let weak = list.downgrade();
        let sticky = pinned.downgrade();
        adj.connect_value_changed(move |a| {
            let (Some(list), Some(sticky), Some(ui)) =
                (weak.upgrade(), sticky.upgrade(), ui.upgrade())
            else {
                return;
            };
            let Some(top) = list.row_at_y(a.value().round() as i32) else {
                return;
            };
            let index = top.index() as usize;
            if current.replace(Some(index)) == Some(index) {
                return;
            }
            let (date, n) = days[index];
            clear(&sticky);
            sticky.append(&heading(date, n));
            ui.show_week(monday(date));
        });
        let timeline = Timeline {
            sidebar,
            overlay,
            scroller,
            list,
            starts,
        };
        if weeks.len() > 1 {
            timeline.jump(self.week.get());
        }
        timeline
    }

    fn sidebar(self: &Rc<Self>, weeks: &Weeks) -> Sidebar {
        let sidebar = column("weeks", 3);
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
        for (&week, entries) in weeks.iter().rev() {
            if last.is_none_or(|d| d.year() != week.year()) {
                let (expander, children) = branch(&sidebar, &week.year().to_string());
                nav.years.insert(week.year(), expander);
                year = children;
            }
            if last.is_none_or(|d| (d.year(), d.month()) != (week.year(), week.month())) {
                let (expander, children) = branch(&year, &week.format("%B").to_string());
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
            inner.append(&label(&entries.len().to_string(), "number"));
            button.set_child(Some(&inner));
            button.set_tooltip_text(Some(&format!(
                "{} · {}",
                range(week, true),
                count(entries.len())
            )));
            self.click(&button, move |ui| ui.jump(week));
            parent.append(&button);
            nav.buttons.insert(week, button);
        }
        nav.select(self.week.get());
        nav
    }
}

struct Sidebar {
    pane: gtk::ScrolledWindow,
    buttons: BTreeMap<NaiveDate, gtk::Button>,
    years: BTreeMap<i32, gtk::Expander>,
    months: BTreeMap<(i32, u32), gtk::Expander>,
}

impl Sidebar {
    fn select(&self, week: NaiveDate) {
        let button = &self.buttons[&week];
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
    starts: BTreeMap<NaiveDate, i32>,
}

impl Timeline {
    pub fn select(&self, previous: NaiveDate, week: NaiveDate) {
        self.sidebar.buttons[&previous].remove_css_class("selected");
        if self.sidebar.pane.is_visible() {
            self.sidebar.select(week);
        }
    }

    pub fn jump(&self, week: NaiveDate) {
        let row = self.list.row_at_index(self.starts[&week]).unwrap();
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

    fn position(&self, anchor: gtk::Widget, offset: f32) {
        let list = self.list.clone();
        let last = list
            .row_at_index(*self.starts.values().next().unwrap())
            .unwrap();
        // Wait for the width change and reserve enough space to put even
        // a short final week at the top of the viewport.
        let first = Cell::new(true);
        self.scroller.add_tick_callback(move |pane, _| {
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
    }
}

fn branch(container: &gtk::Box, name: &str) -> (gtk::Expander, gtk::Box) {
    let branch = gtk::Expander::new(Some(name));
    branch.add_css_class("tree-node");
    let nested = column("branch", 2);
    branch.set_child(Some(&nested));
    container.append(&branch);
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
