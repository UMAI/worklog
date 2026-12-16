use super::Draft;
use gtk::{gdk, glib, prelude::*};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};
use worklog::{Store, add_tag};

pub(super) struct TagField {
    pub row: gtk::Box,
    pub input: gtk::Entry,
    pub popup: gtk::Box,
    chips: gtk::Box,
    confirmed: RefCell<Vec<String>>,
    known: RefCell<BTreeMap<String, String>>,
    requested: OnceCell<()>,
    choices: RefCell<Vec<String>>,
    selected: Cell<Option<usize>>,
}

impl TagField {
    pub fn new(draft: &Draft) -> Rc<Self> {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.add_css_class("tags");
        row.append(&gtk::Image::from_icon_name("tag-symbolic"));

        let chips = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let strip = gtk::ScrolledWindow::builder()
            .child(&chips)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .max_content_width(178)
            .valign(gtk::Align::Center)
            .build();
        // Wait for the viewport to finish allocating the new row before scrolling.
        strip.hadjustment().connect_changed(|adj| {
            let adj = adj.clone();
            glib::idle_add_local_once(move || adj.set_value(adj.upper() - adj.page_size()));
        });
        row.append(&strip);
        let input = gtk::Entry::builder()
            .text(&draft.pending_tag)
            .width_chars(1)
            .max_width_chars(6)
            .hexpand(true)
            .build();
        input.set_position(-1);
        row.append(&input);

        // Stay inside the capture window so suggestions never take keyboard focus.
        let popup = gtk::Box::new(gtk::Orientation::Vertical, 0);
        popup.add_css_class("suggestions");
        popup.set_halign(gtk::Align::Start);
        popup.set_valign(gtk::Align::End);
        popup.set_visible(false);
        let field = Rc::new(Self {
            row,
            input,
            popup,
            chips,
            confirmed: RefCell::new(draft.tags.clone()),
            known: RefCell::default(),
            requested: OnceCell::new(),
            choices: RefCell::default(),
            selected: Cell::new(None),
        });
        field.render_chips();
        field
    }

    pub fn focused(&self) -> bool {
        self.input.focus_child().is_some()
    }

    pub fn has_selection(&self) -> bool {
        self.selected.get().is_some()
    }

    pub fn confirmed(&self) -> Vec<String> {
        self.confirmed.borrow().clone()
    }

    fn render_chips(self: &Rc<Self>) {
        while let Some(child) = self.chips.first_child() {
            self.chips.remove(&child);
        }
        let tags = self.confirmed.borrow();
        self.input
            .set_placeholder_text(tags.is_empty().then_some("Add tags"));
        for (index, tag) in tags.iter().enumerate() {
            let chip = gtk::Button::new();
            chip.add_css_class("chip");
            chip.set_focusable(false);
            chip.set_tooltip_text(Some(&format!("Remove {tag}")));
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
            let mut short: String = tag.chars().take(14).collect();
            if short.len() < tag.len() {
                short.push('…');
            }
            content.append(&gtk::Label::new(Some(&short)));
            content.append(&gtk::Label::new(Some("×")));
            chip.set_child(Some(&content));
            chip.connect_clicked(glib::clone!(
                #[weak(rename_to = field)]
                self,
                move |_| {
                    field.confirmed.borrow_mut().remove(index);
                    field.render_chips();
                    field.input.grab_focus_without_selecting();
                    field.dismiss();
                }
            ));
            self.chips.append(&chip);
        }
    }

    pub fn dismiss(&self) {
        self.selected.set(None);
        self.choices.borrow_mut().clear();
        self.popup.set_visible(false);
    }

    pub fn clear(self: &Rc<Self>) {
        self.confirmed.borrow_mut().clear();
        self.input.set_text("");
        self.render_chips();
    }

    pub fn refresh(self: &Rc<Self>, store: &Store) {
        self.dismiss();
        if !self.focused() {
            return;
        }
        // Scan only when tags are used, and never on GTK's input thread.
        if self.requested.set(()).is_ok() {
            let store = store.clone();
            let field = Rc::downgrade(self);
            glib::spawn_future_local(async move {
                let result = gtk::gio::spawn_blocking(move || {
                    let scan = store.scan();
                    for issue in scan.issues {
                        eprintln!("Worklog: {issue:#}");
                    }
                    let mut tags = BTreeMap::new();
                    for tag in scan.entries.into_iter().flat_map(|entry| entry.tags) {
                        tags.entry(tag.to_lowercase()).or_insert(tag);
                    }
                    tags
                })
                .await;
                if let (Ok(tags), Some(field)) = (result, field.upgrade()) {
                    field.known.replace(tags);
                    if field.focused() {
                        field.suggest();
                    }
                }
            });
        }
        self.suggest();
    }

    fn suggest(self: &Rc<Self>) {
        let text = self.input.text();
        // Pasting several words commits all but the unfinished last one.
        if let Some((complete, rest)) = text.rsplit_once(char::is_whitespace) {
            for word in complete.split_whitespace() {
                add_tag(&mut self.confirmed.borrow_mut(), word);
            }
            self.render_chips();
            self.input.set_text(rest);
            self.input.set_position(-1);
            return;
        }
        if text.is_empty() {
            return;
        }
        let prefix = text.to_lowercase();
        let tags = self.confirmed.borrow();
        let known = self.known.borrow();
        self.choices.borrow_mut().extend(
            known
                .iter()
                .filter(|(key, _)| key.starts_with(&prefix))
                .filter(|(key, _)| !tags.iter().any(|tag| tag.to_lowercase() == **key))
                .take(3)
                .map(|(_, label)| label.clone()),
        );
        if !self.choices.borrow().is_empty() {
            self.show_choices();
        }
    }

    fn show_choices(self: &Rc<Self>) {
        while let Some(child) = self.popup.first_child() {
            self.popup.remove(&child);
        }
        for (index, tag) in self.choices.borrow().iter().enumerate() {
            let button = gtk::Button::new();
            button.set_focusable(false);
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            let label = gtk::Label::builder()
                .label(tag)
                .xalign(0.0)
                .hexpand(true)
                .max_width_chars(22)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            line.append(&label);
            // Reserve the shortcut's space so highlighting never resizes the popup.
            let shortcut = gtk::Label::new(Some("↵ Add"));
            shortcut.add_css_class("add-hint");
            if self.selected.get() == Some(index) {
                button.add_css_class("chosen");
            } else {
                shortcut.set_opacity(0.0);
            }
            line.append(&shortcut);
            button.set_child(Some(&line));
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = field)]
                self,
                move |_| {
                    field.selected.set(Some(index));
                    field.commit();
                }
            ));
            self.popup.append(&button);
        }
        self.popup.set_visible(true);
        // Rows changed while hidden. Invalidate the previous result set's height.
        self.popup.queue_resize();
    }

    pub fn commit(self: &Rc<Self>) {
        let tag = match self.selected.get() {
            Some(i) => self.choices.borrow()[i].clone(),
            None => self.input.text().to_string(),
        };
        add_tag(&mut self.confirmed.borrow_mut(), &tag);
        self.dismiss();
        self.input.set_text("");
        self.render_chips();
    }

    pub fn key(self: &Rc<Self>, key: gdk::Key) -> bool {
        use gdk::Key;
        let count = self.choices.borrow().len();
        match key {
            Key::space => self.commit(),
            Key::Return | Key::KP_Enter if self.has_selection() => self.commit(),
            Key::BackSpace if self.input.text().is_empty() => {
                self.confirmed.borrow_mut().pop();
                self.render_chips();
            }
            Key::Up | Key::Down if count > 0 => {
                let next = if key == Key::Down {
                    self.selected.get().map_or(0, |i| (i + 1) % count)
                } else {
                    (self.selected.get().unwrap_or(0) + count - 1) % count
                };
                self.selected.set(Some(next));
                self.show_choices();
            }
            _ => return false,
        }
        true
    }
}
