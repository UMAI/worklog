//! A ListView with one item per entry and lazy rendering near the viewport.
use super::*;
use gtk::{gio, glib::BoxedAnyObject};
use std::collections::HashMap;
use std::rc::Weak;
use uuid::Uuid;

// GTK binds about 200 items at a time. Give offscreen rows a height without
// building their Markdown, links and tags until they approach the viewport.
const BUFFER: u32 = 4;
const DAY_HEIGHT: i32 = 54;

fn jump_range(pos: u32, height: i32) -> (u32, u32) {
    // At the default size even single-line notes fit in 14 rows. scroll_to()
    // can bring the target into view at either end of the viewport.
    let page = 14.max(height.max(0) as u32 / 48 + 1);
    (pos.saturating_sub(page), pos.saturating_add(page - 1))
}

fn estimate(entry: &Entry) -> i32 {
    let extra = entry.body.lines().skip(1).take(16).count() as i32;
    50 + 25 * extra + if entry.tags.is_empty() { 0 } else { 32 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    index: Option<usize>,
    date: NaiveDate,
    count: usize,
    first: bool,
}

#[derive(Default)]
struct Rows {
    items: Vec<Item>,
    starts: BTreeMap<NaiveDate, u32>,
}

impl Rows {
    fn new(weeks: &Weeks, indices: &HashMap<Uuid, usize>, today: NaiveDate) -> Self {
        let mut rows = Self::default();
        for (&week, entries) in weeks.iter().rev() {
            rows.starts.insert(week, rows.items.len() as u32);
            if entries.is_empty() {
                rows.items.push(Item {
                    index: None,
                    date: today,
                    count: 0,
                    first: true,
                });
            }
            for day in entries.chunk_by(|x, y| x.date == y.date) {
                for (i, entry) in day.iter().enumerate() {
                    rows.items.push(Item {
                        index: Some(indices[&entry.id]),
                        date: entry.date,
                        count: day.len(),
                        first: i == 0,
                    });
                }
            }
        }
        rows
    }
}

pub(super) struct Feed {
    ui: Weak<Review>,
    date: NaiveDate,
    indices: HashMap<Uuid, usize>,
    list: gtk::ListView,
    scroller: gtk::ScrolledWindow,
    model: gio::ListStore,
    starts: RefCell<BTreeMap<NaiveDate, u32>>,
    bound: RefCell<BTreeMap<u32, gtk::Box>>,
    // Inclusive positions to populate when GTK binds new rows.
    wanted: Cell<(u32, u32)>,
    // Entry index -> (allocated width, height without day heading).
    heights: RefCell<HashMap<usize, (i32, i32)>>,
    target: Cell<Option<(u32, f32)>>,
}

impl Feed {
    pub fn new(ui: &Rc<Review>, date: NaiveDate) -> Rc<Self> {
        let model = gio::ListStore::new::<BoxedAnyObject>();
        let factory = gtk::SignalListItemFactory::new();
        let selection = gtk::NoSelection::new(Some(model.clone()));
        let list = gtk::ListView::new(Some(selection), Some(factory.clone()));
        list.add_css_class("feed");
        let scroller = scroll(&list);
        let indices = ui
            .data
            .borrow()
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        let feed = Rc::new(Self {
            ui: Rc::downgrade(ui),
            date,
            indices,
            list,
            scroller,
            model,
            starts: RefCell::default(),
            bound: RefCell::default(),
            wanted: Cell::new(jump_range(0, 0)),
            heights: RefCell::default(),
            target: Cell::new(None),
        });
        factory.connect_setup(|_, object| {
            let item = object.downcast_ref::<gtk::ListItem>().unwrap();
            item.set_activatable(false);
            item.set_selectable(false);
            item.set_child(Some(&column("day-group", 0)));
        });
        let weak = Rc::downgrade(&feed);
        factory.connect_bind(move |_, object| {
            let Some(feed) = weak.upgrade() else { return };
            let Some(ui) = feed.ui.upgrade() else { return };
            let item = object.downcast_ref::<gtk::ListItem>().unwrap();
            let section = item.child().and_downcast::<gtk::Box>().unwrap();
            let data = item.item().and_downcast::<BoxedAnyObject>().unwrap();
            let row = data.borrow::<Item>();
            let (lo, hi) = feed.wanted.get();
            if let Some(i) = row.index
                && !(lo..=hi).contains(&item.position())
            {
                let height = feed
                    .heights
                    .borrow()
                    .get(&i)
                    .filter(|(width, _)| *width == feed.list.width())
                    .map(|&(_, h)| h)
                    .unwrap_or_else(|| estimate(&ui.data.borrow().entries[i]));
                section.set_height_request(height + if row.first { DAY_HEIGHT } else { 0 });
            } else {
                Self::populate(&ui, &section, &row);
            }
            feed.bound.borrow_mut().insert(item.position(), section);
        });
        let weak = Rc::downgrade(&feed);
        factory.connect_unbind(move |_, object| {
            let item = object.downcast_ref::<gtk::ListItem>().unwrap();
            let section = item.child().and_downcast::<gtk::Box>().unwrap();
            if let Some(feed) = weak.upgrade() {
                // GTK may bind the replacement before unbinding the old item
                // at the same position during a filter change.
                let mut bound = feed.bound.borrow_mut();
                let pos = item.position();
                if bound.get(&pos) == Some(&section) {
                    bound.remove(&pos);
                }
            }
            section.set_height_request(-1);
            section.set_margin_bottom(0);
            clear(&section);
        });
        // A wheel flick or scrollbar drag can skip the preload buffer. Finish
        // filling newly visible rows during layout, before GTK paints the frame.
        let handler = Rc::new(Cell::new(None));
        let on_map = handler.clone();
        let weak = Rc::downgrade(&feed);
        feed.list.connect_map(move |list| {
            let clock = list.frame_clock().unwrap();
            let weak = weak.clone();
            let id = clock.connect_layout(move |_| {
                if let Some(feed) = weak.upgrade() {
                    feed.sync();
                }
            });
            on_map.set(Some((clock, id)));
        });
        feed.list.connect_unmap(move |_| {
            if let Some((clock, id)) = handler.take() {
                clock.disconnect(id);
            }
        });
        feed
    }

    fn populate(ui: &Rc<Review>, section: &gtk::Box, row: &Item) {
        section.set_height_request(-1);
        if row.first {
            section.append(&heading(row.date, row.count));
        }
        if let Some(i) = row.index {
            section.append(&ui.entry_line(&ui.data.borrow().entries[i]));
        } else {
            section.append(&empty(
                "No entries this week",
                "Saved entries will appear here.",
            ));
        }
    }

    fn item(&self, pos: u32) -> Option<Item> {
        let data = self.model.item(pos).and_downcast::<BoxedAnyObject>()?;
        Some(*data.borrow::<Item>())
    }

    fn prepare(&self, range: (u32, u32)) {
        self.wanted.set(range);
        let Some(ui) = self.ui.upgrade() else { return };
        for (&pos, section) in self.bound.borrow().range(range.0..=range.1) {
            if section.first_child().is_none()
                && let Some(row) = self.item(pos)
            {
                Self::populate(&ui, section, &row);
            }
        }
    }

    fn prefetch(&self) {
        let bound = self.bound.borrow();
        let mut visible = bound.iter().filter(|(_, s)| s.is_mapped());
        let Some((&first, _)) = visible.next() else {
            return;
        };
        let last = visible.next_back().map_or(first, |(&pos, _)| pos);
        for (&pos, section) in bound.range(first..=last) {
            if section.is_mapped()
                && section.height() > 0
                && section.first_child().is_some()
                && let Some(row) = self.item(pos)
                && let Some(index) = row.index
            {
                let header = if row.first { DAY_HEIGHT } else { 0 };
                self.heights
                    .borrow_mut()
                    .insert(index, (section.width(), section.height() - header));
            }
        }
        drop(bound);
        self.prepare((first.saturating_sub(BUFFER), last.saturating_add(BUFFER)));
    }

    pub fn scroller(&self) -> &gtk::ScrolledWindow {
        &self.scroller
    }

    pub fn filter(&self, weeks: &Weeks, selected: NaiveDate) {
        self.target.set(None);
        let rows = Rows::new(weeks, &self.indices, self.date);
        let start = rows.starts.get(&selected).copied().unwrap_or_default();
        self.wanted.set(jump_range(start, self.list.height()));
        self.starts.replace(rows.starts);
        let items: Vec<_> = rows.items.into_iter().map(BoxedAnyObject::new).collect();
        self.model.splice(0, self.model.n_items(), &items);
    }

    pub fn jump(&self, week: NaiveDate) {
        let Some(&pos) = self.starts.borrow().get(&week) else {
            return;
        };
        // Change the header and sidebar ahead of layout so GTK can place the
        // destination and its heading in the same frame.
        self.pin(pos);
        self.prepare(jump_range(pos, self.list.height()));
        self.target.set(Some((pos, 0.)));
        self.list
            .scroll_to(pos, gtk::ListScrollFlags::empty(), None);
        self.list.queue_allocate();
    }

    pub fn preserve_position(&self) {
        if let Some((pos, y)) = self.top() {
            self.target.set(Some((pos, -y)));
        }
    }

    fn top(&self) -> Option<(u32, f32)> {
        self.bound.borrow().iter().find_map(|(&pos, section)| {
            if !section.is_mapped() {
                return None;
            }
            let bounds = section.compute_bounds(&self.list)?;
            (bounds.height() > 0. && bounds.y() + bounds.height() > 0.5 && bounds.y() <= 0.5)
                .then_some((pos, bounds.y()))
        })
    }

    fn sync(&self) {
        // A short final week needs enough space below it to align at the top.
        // Its last row may be bound but still just outside the viewport.
        let Some(&last) = self.starts.borrow().values().next() else {
            return;
        };
        let bound = self.bound.borrow();
        if let Some(end) = bound.get(&(self.model.n_items() - 1))
            && bound.get(&last).is_some_and(|first| first.is_mapped())
        {
            let mut spare = self.list.height() + end.margin_bottom();
            for (_, row) in bound.range(last..) {
                spare -= row.measure(gtk::Orientation::Vertical, self.list.width()).1;
            }
            if end.margin_bottom() != spare.max(0) {
                end.set_margin_bottom(spare.max(0));
                return;
            }
        }
        drop(bound);
        if let Some((pos, offset)) = self.target.take() {
            let bounds = self
                .bound
                .borrow()
                .get(&pos)
                .and_then(|row| row.compute_bounds(&self.list));
            if let Some(rect) = bounds
                && rect.height() > 0.
            {
                let delta = rect.y() + offset.min(rect.height() - 1.);
                if delta.abs() > 0.5 {
                    let adj = self.scroller.vadjustment();
                    adj.set_value(adj.value() + delta as f64);
                    return;
                }
            }
        }
        self.prefetch();
        if let Some((pos, _)) = self.top() {
            self.pin(pos);
        }
    }

    fn pin(&self, pos: u32) {
        let Some(row) = self.item(pos) else { return };
        if let Some(ui) = self.ui.upgrade()
            && let Some(timeline) = ui.timeline.borrow().as_ref()
        {
            timeline.pin(&ui, row.date, row.count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::demo;

    #[test]
    fn jump_preloads_a_page_in_either_direction_without_wrapping() {
        assert_eq!(jump_range(0, 0), (0, 13));
        let (lo, hi) = jump_range(500, 1200);
        assert!(lo <= 475 && hi >= 524);
        assert_eq!(jump_range(u32::MAX, 1200).1, u32::MAX);
    }

    #[test]
    fn filtered_rows_recompute_date_headings_counts_and_week_offsets() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let data = demo::sample(today, None);
        let indices = data
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        let filter = Filter {
            tag: Some("atlas".into()),
            ..Default::default()
        };
        let weeks = filter.weeks(&data.entries);
        let rows = Rows::new(&weeks, &indices, today);
        assert_eq!(
            rows.items.len(),
            weeks.values().map(Vec::len).sum::<usize>()
        );
        for (i, row) in rows.items.iter().enumerate() {
            let entry = &data.entries[row.index.unwrap()];
            assert!(entry.tags.iter().any(|tag| tag == "atlas"));
            assert_eq!(row.date, entry.date);
            assert_eq!(row.first, i == 0 || rows.items[i - 1].date != row.date);
            assert_eq!(
                row.count,
                rows.items.iter().filter(|r| r.date == row.date).count()
            );
            let week = monday(row.date);
            if i == 0 || monday(rows.items[i - 1].date) != week {
                assert_eq!(rows.starts[&week], i as u32);
            }
        }
        assert_eq!(rows.items[0].count, 2);
    }

    #[test]
    fn empty_current_week_is_distinct_from_no_matches() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let mut weeks = Weeks::new();
        let indices = HashMap::new();
        assert!(Rows::new(&weeks, &indices, today).items.is_empty());
        weeks.insert(monday(today), vec![]);
        let rows = Rows::new(&weeks, &indices, today);
        assert_eq!(rows.starts[&monday(today)], 0);
        assert_eq!(
            rows.items,
            [Item {
                date: today,
                index: None,
                first: true,
                count: 0
            }]
        );
    }
}
