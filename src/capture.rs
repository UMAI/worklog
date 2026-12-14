use gtk::{gdk, glib, prelude::*};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};
use worklog::{Draft, Store};

pub fn run() -> glib::ExitCode {
    // Set the capture default before GTK initializes. Respect a caller's override.
    glib::setenv("GSK_RENDERER", "cairo", false).expect("setting the capture renderer");
    let app = gtk::Application::builder()
        .application_id("dev.worklog.capture.gtk")
        .build();
    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
        } else {
            open(app);
        }
    });
    app.run_with_args(&["worklog"])
}

struct Editor {
    store: Store,
    body: gtk::TextView,
    tags: gtk::Entry,
    date: gtk::Entry,
    hint: gtk::Label,
    known: OnceCell<BTreeSet<String>>,
    choices: RefCell<Vec<String>>,
    selected: Cell<Option<usize>>,
    closing: Cell<bool>,
}

impl Editor {
    fn draft(&self) -> Draft {
        let buffer = self.body.buffer();
        Draft {
            body: buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .to_string(),
            tags: self.tags.text().into(),
            date: self.date.text().into(),
        }
    }

    fn message(&self, text: &str, class: &str) {
        self.hint.set_css_classes(&["hint", class]);
        self.hint.set_text(text);
    }

    fn refresh(&self) {
        self.selected.set(None);
        self.choices.borrow_mut().clear();
        if self.tags.focus_child().is_some() {
            let prefix = self
                .tags
                .text()
                .rsplit(',')
                .next()
                .unwrap()
                .trim()
                .to_lowercase();
            let known = self.known.get_or_init(|| self.store.tags());
            if !prefix.is_empty() {
                self.choices.borrow_mut().extend(
                    known
                        .iter()
                        .filter(|t| t.to_lowercase().starts_with(&prefix))
                        .take(3)
                        .cloned(),
                );
            }
            if self.choices.borrow().is_empty() {
                self.message("Separate tags with commas", "help");
            } else {
                self.show_choices();
            }
        } else if self.date.focus_child().is_some() {
            self.message("YYYY-MM-DD     ·     Leave blank for today", "help");
        } else {
            self.message(
                "Shift + Enter   New line       ·       Tab   Tags & date",
                "help",
            );
        }
    }

    fn show_choices(&self) {
        let mut labels = self.choices.borrow().clone();
        if let Some(i) = self.selected.get() {
            labels[i].insert_str(0, "✓ ");
        }
        self.message(
            &format!("↑ ↓   {}", labels.join("     ")),
            if self.selected.get().is_some() {
                "selected"
            } else {
                "help"
            },
        );
    }

    fn commit(&self, another: bool) {
        let mut tags = self
            .tags
            .text()
            .split(',')
            .map(|s| s.trim().to_owned())
            .collect::<Vec<_>>();
        if let Some(i) = self.selected.get() {
            *tags.last_mut().unwrap() = self.choices.borrow()[i].clone();
        }
        tags.retain(|t| !t.is_empty());
        let mut value = tags.join(", ");
        if another && !value.is_empty() {
            value.push_str(", ");
        }
        self.tags.set_text(&value);
        self.tags.set_position(-1);
        self.refresh();
    }

    fn finish(&self, action: Action) {
        if self.closing.replace(true) {
            return;
        }
        let result = match action {
            Action::Save => {
                self.commit(false);
                self.store.save(&self.draft())
            }
            Action::Pause => self.store.pause(&self.draft()),
            Action::Discard => self.store.discard(),
        };
        match result {
            Ok(()) => self
                .body
                .root()
                .unwrap()
                .downcast::<gtk::Window>()
                .unwrap()
                .close(),
            Err(e) => {
                self.closing.set(false);
                self.message(&e, "problem");
            }
        }
    }

    fn key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key;
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        let count = self.choices.borrow().len();
        match key {
            Key::Escape if count > 0 => {
                self.choices.borrow_mut().clear();
                self.selected.set(None);
                self.message("Separate tags with commas", "help");
            }
            Key::Escape => self.finish(Action::Discard),
            Key::Return | Key::KP_Enter if !(shift && self.body.has_focus()) => {
                self.finish(Action::Save)
            }
            Key::Tab | Key::ISO_Left_Tab => {
                let current = if self.tags.focus_child().is_some() {
                    self.commit(false);
                    1
                } else if self.date.focus_child().is_some() {
                    2
                } else {
                    0
                };
                match (current + if shift { 2 } else { 1 }) % 3 {
                    0 => self.body.grab_focus(),
                    1 => self.tags.grab_focus_without_selecting(),
                    _ => self.date.grab_focus(),
                };
            }
            Key::comma if self.tags.focus_child().is_some() => self.commit(true),
            Key::Up | Key::Down if self.tags.focus_child().is_some() && count > 0 => {
                let next = if key == Key::Down {
                    self.selected.get().map_or(0, |i| (i + 1) % count)
                } else {
                    (self.selected.get().unwrap_or(0) + count - 1) % count
                };
                self.selected.set(Some(next));
                self.show_choices();
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }
}

enum Action {
    Save,
    Pause,
    Discard,
}

fn field(placeholder: &str, value: &str, icon: &str) -> gtk::Entry {
    let entry = gtk::Entry::builder()
        .placeholder_text(placeholder)
        .text(value)
        .primary_icon_name(icon)
        .width_chars(1)
        .build();
    entry.set_position(-1);
    entry
}

fn open(app: &gtk::Application) {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(include_str!("capture.css"));
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Worklog · Capture")
        .decorated(false)
        .resizable(false)
        .default_width(580)
        .default_height(244)
        .build();
    // GTK 4.14 can still request server decorations on Wayland when
    // decorated(false) is set. Claim the titlebar before realization so
    // COSMIC leaves the in-panel WindowHandle as the only header.
    let titlebar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    titlebar.set_visible(false);
    window.set_titlebar(Some(&titlebar));

    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("panel");
    window.set_child(Some(&panel));

    let handle = gtk::WindowHandle::new();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("heading");
    handle.set_child(Some(&header));
    panel.append(&handle);
    let mark = gtk::Image::from_pixbuf(Some(
        &gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(include_bytes!("icon.png")))
            .unwrap(),
    ));
    mark.set_pixel_size(22);
    header.append(&mark);
    header.append(&gtk::Label::new(Some("Worklog")));
    let cancel = gtk::Button::with_label("Esc");
    cancel.add_css_class("cancel");
    cancel.set_tooltip_text(Some("Discard and close"));
    cancel.set_hexpand(true);
    cancel.set_halign(gtk::Align::End);
    header.append(&cancel);

    let store = Store::new(worklog::directory());
    let restored = store.resume();
    let draft = restored.as_ref().ok();
    let body = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .build();
    let placeholder = gtk::Label::new(Some("What did you work on?"));
    placeholder.set_halign(gtk::Align::Start);
    placeholder.set_valign(gtk::Align::Start);
    placeholder.add_css_class("placeholder");
    placeholder.set_can_target(false);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    let overlay = gtk::Overlay::new();
    overlay.add_css_class("editor");
    overlay.set_child(Some(&scroll));
    overlay.add_overlay(&placeholder);
    panel.append(&overlay);
    let hint = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    panel.append(&hint);
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 13);
    footer.add_css_class("footer");
    panel.append(&footer);
    let tags = field("Add tags", draft.map_or("", |d| &d.tags), "tag-symbolic");
    tags.set_hexpand(true);
    let date = field(
        "Today",
        draft.map_or("", |d| &d.date),
        "x-office-calendar-symbolic",
    );
    date.set_max_width_chars(10);
    date.set_width_request(141);
    date.set_tooltip_text(Some("YYYY-MM-DD, blank for today"));
    let save = gtk::Button::with_label("Save   ↵");
    save.add_css_class("save");
    footer.append(&tags);
    footer.append(&date);
    footer.append(&save);

    let buffer = body.buffer();
    buffer.set_text(draft.map_or("", |d| &d.body));
    buffer.place_cursor(&buffer.end_iter());
    placeholder.set_visible(buffer.char_count() == 0);
    let editor = Rc::new(Editor {
        store,
        body,
        tags,
        date,
        hint,
        known: OnceCell::new(),
        choices: RefCell::default(),
        selected: Cell::new(None),
        closing: Cell::new(false),
    });
    buffer.connect_changed(glib::clone!(
        #[weak]
        editor,
        move |buffer| {
            placeholder.set_visible(buffer.char_count() == 0);
            editor.refresh();
        }
    ));
    for entry in [&editor.tags, &editor.date] {
        entry.connect_changed(glib::clone!(
            #[weak]
            editor,
            move |_| editor.refresh()
        ));
    }
    window.connect_focus_widget_notify(glib::clone!(
        #[weak]
        editor,
        move |_| editor.refresh()
    ));
    cancel.connect_clicked(glib::clone!(
        #[weak]
        editor,
        move |_| editor.finish(Action::Discard)
    ));
    save.connect_clicked(glib::clone!(
        #[weak]
        editor,
        move |_| editor.finish(Action::Save)
    ));
    window.connect_is_active_notify(glib::clone!(
        #[weak]
        editor,
        move |win| {
            if !win.is_active() {
                editor.finish(Action::Pause);
            }
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    editor.body.grab_focus();
    editor.refresh();
    if let Err(e) = restored {
        editor.message(&e, "problem");
    }
    keys.connect_key_pressed(move |_, key, _, mods| editor.key(key, mods));
    window.add_controller(keys);
    window.present();
}
