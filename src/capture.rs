mod draft;
mod tags;

use draft::{Draft, DraftFile, Field};
use gtk::{gdk, glib, prelude::*};
use std::{cell::Cell, rc::Rc, time::Duration};
use tags::TagField;
use worklog::Store;

const WIDTH: i32 = 580;
const MIN_HEIGHT: i32 = 244;
const AUTOSAVE_DELAY: Duration = Duration::from_secs(15);

pub fn run() -> glib::ExitCode {
    // SAFETY: capture starts on the main thread before GTK or any workers.
    // Leave an explicit renderer override intact.
    unsafe { glib::setenv("GSK_RENDERER", "cairo", false) }.expect("setting the capture renderer");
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
    drafts: DraftFile,
    autosave: Cell<Option<glib::SourceId>>,
    focus: Cell<Field>,
    body: gtk::TextView,
    tags: Rc<TagField>,
    date: gtk::Entry,
    hint: gtk::Label,
    draft_status: gtk::Label,
    save: gtk::Button,
    closing: Cell<bool>,
}

impl Editor {
    fn draft(&self) -> Draft {
        let buffer = self.body.buffer();
        let focus = self.focus.get();
        let cursor = match focus {
            Field::Body => buffer.cursor_position(),
            Field::Tags => self.tags.input.position(),
            Field::Date => self.date.position(),
        };
        Draft {
            body: buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .to_string(),
            tags: self.tags.confirmed(),
            pending_tag: self.tags.input.text().into(),
            date: self.date.text().into(),
            focus,
            cursor: Some(cursor),
        }
    }

    fn restore_focus(&self, draft: &Draft) {
        let pos = draft.cursor.unwrap_or(-1);
        match draft.focus {
            Field::Body => {
                let buffer = self.body.buffer();
                self.body.grab_focus();
                buffer.place_cursor(&buffer.iter_at_offset(pos));
            }
            Field::Tags | Field::Date => {
                let entry = if draft.focus == Field::Tags {
                    &self.tags.input
                } else {
                    &self.date
                };
                entry.grab_focus_without_selecting();
                entry.set_position(pos);
            }
        }
    }

    fn cancel_autosave(&self) {
        if let Some(timer) = self.autosave.take() {
            timer.remove();
        }
    }

    fn activity(self: &Rc<Self>) {
        if self.closing.get() {
            return;
        }
        self.draft_status.set_visible(false);
        self.cancel_autosave();
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(AUTOSAVE_DELAY, move || {
            if let Some(editor) = weak.upgrade() {
                editor.autosave.take();
                match editor.drafts.persist(editor.draft()) {
                    Ok(()) => editor.draft_status.set_visible(editor.drafts.has_draft()),
                    Err(e) => {
                        editor.tags.dismiss();
                        editor.message(&e, "problem");
                    }
                }
            }
        });
        self.autosave.set(Some(timer));
    }

    fn clear(&self) {
        self.tags.dismiss();
        if let Err(e) = self.drafts.discard() {
            self.message(&e, "problem");
            return;
        }
        self.body.buffer().set_text("");
        self.tags.clear();
        self.date.set_text("");
        self.body.grab_focus();
        self.refresh();
        self.draft_status.set_visible(false);
        // Resetting fields also emitted change signals.
        self.cancel_autosave();
    }

    fn escape(&self) {
        if self.tags.popup.is_visible() {
            self.tags.dismiss();
        } else {
            self.finish(Action::Pause);
        }
    }

    fn message(&self, text: &str, class: &str) {
        self.hint.set_css_classes(&["hint", class]);
        self.hint.set_text(text);
    }

    fn refresh(&self) {
        self.tags.refresh(&self.store);
        if self.tags.focused() {
            self.focus.set(Field::Tags);
            self.message("Space   Add tag", "help");
        } else if self.date.focus_child().is_some() {
            self.focus.set(Field::Date);
            self.message("YYYY-MM-DD     ·     Leave blank for today", "help");
        } else {
            if self.body.has_focus() {
                self.focus.set(Field::Body);
            }
            self.message("Shift + Enter   New line", "help");
        }
    }

    fn prepare_close(&self, action: Action) -> bool {
        if self.closing.replace(true) {
            return false;
        }
        let result = match action {
            Action::Save => self.drafts.submit(self.draft(), &self.store),
            Action::Pause => self.drafts.persist(self.draft()),
        };
        match result {
            Ok(()) => {
                self.cancel_autosave();
                true
            }
            Err(e) => {
                self.closing.set(false);
                self.tags.dismiss();
                self.message(&e, "problem");
                false
            }
        }
    }

    fn finish(&self, action: Action) {
        if self.prepare_close(action) {
            self.body
                .root()
                .unwrap()
                .downcast::<gtk::Window>()
                .unwrap()
                .close();
        }
    }

    fn key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key;
        let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
        if self.tags.focused() && self.tags.key(key) {
            if self.tags.has_selection() {
                self.save.set_label("Save");
            }
            return glib::Propagation::Stop;
        }
        match key {
            Key::Escape => self.escape(),
            Key::Return | Key::KP_Enter if !(shift && self.body.has_focus()) => {
                self.finish(Action::Save)
            }
            Key::Tab | Key::ISO_Left_Tab => {
                let current = if self.tags.focused() {
                    self.tags.commit();
                    1
                } else if self.date.focus_child().is_some() {
                    2
                } else {
                    0
                };
                match (current + if shift { 2 } else { 1 }) % 3 {
                    0 => self.body.grab_focus(),
                    1 => self.tags.input.grab_focus_without_selecting(),
                    _ => self.date.grab_focus(),
                };
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }
}

enum Action {
    Save,
    Pause,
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

fn theme_css() -> &'static str {
    match std::env::var("WORKLOG_THEME").as_deref() {
        Ok("straw") => include_str!("themes/straw.css"),
        Ok("honey") | Err(_) => include_str!("themes/honey.css"),
        Ok("porcelain") => include_str!("themes/porcelain.css"),
        Ok("spruce") => include_str!("themes/spruce.css"),
        Ok("chalk") => include_str!("themes/chalk.css"),
        Ok("pewter") => include_str!("themes/pewter.css"),
        Ok("carbon") => include_str!("themes/carbon.css"),
        Ok(name) => {
            eprintln!("Unknown Worklog theme {name:?}, using honey");
            include_str!("themes/honey.css")
        }
    }
}

fn worklog_mark() -> gtk::DrawingArea {
    let mark = gtk::DrawingArea::builder()
        .content_width(22)
        .content_height(22)
        .valign(gtk::Align::Center)
        .build();
    mark.add_css_class("mark");
    mark.set_draw_func(|area, cr, _, _| {
        cr.set_source_color(&area.color());
        cr.set_line_width(2.5);
        for x in [5.0, 9.25, 13.5] {
            cr.move_to(x, 15.5);
            cr.rel_line_to(3.5, -9.0);
        }
        cr.stroke().expect("draw Worklog mark");
    });
    mark
}

fn configure_height(
    window: &gtk::ApplicationWindow,
    panel: gtk::Box,
    scroll: gtk::ScrolledWindow,
    body: &gtk::TextView,
) {
    // Resizing can interrupt GTK's scroll to the end of a paste.
    scroll.vadjustment().connect_page_size_notify(glib::clone!(
        #[weak]
        body,
        move |adj| {
            let adj = adj.clone();
            glib::idle_add_local_once(move || {
                let buffer = body.buffer();
                if buffer.cursor_position() == buffer.char_count() {
                    adj.set_value(adj.upper() - adj.page_size());
                } else {
                    body.scroll_mark_onscreen(&buffer.get_insert());
                }
            });
        }
    ));

    window.connect_realize(move |window| {
        let surface = window.surface().expect("realized window");
        let vertical = gtk::Orientation::Vertical;
        // Limit the whole window, including the header, hints, footer and margins.
        let fixed = panel.measure(vertical, WIDTH).0 - scroll.measure(vertical, -1).0;
        let scroll = scroll.clone();
        let limit = move |monitor: Option<&gdk::Monitor>| {
            // Wayland may report the monitor only after the first frame.
            let height = monitor.map_or(MIN_HEIGHT, |m| m.geometry().height() * 3 / 5);
            scroll.set_max_content_height((height.max(MIN_HEIGHT) - fixed).max(1));
        };
        limit(surface.display().monitor_at_surface(&surface).as_ref());
        surface.connect_enter_monitor(move |_, monitor| limit(Some(monitor)));
    });
}

fn open(app: &gtk::Application) {
    let display = gdk::Display::default().expect("GTK display");
    let wayland = display.downcast_ref::<gdk4_wayland::WaylandDisplay>();
    let provider = gtk::CssProvider::new();
    // Older GTK versions reject backdrop-filter even on an unused selector.
    let frost = gtk::minor_version() >= 24
        && std::env::var("WORKLOG_BLUR").as_deref() != Ok("0")
        && wayland.is_some_and(|wl| wl.query_registry("ext_background_effect_manager_v1"));
    let mut css = [theme_css(), include_str!("capture.css")].concat();
    if frost {
        css.push_str(include_str!("frosted.css"));
    }
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Worklog · Capture")
        .decorated(false)
        .resizable(false)
        .default_width(WIDTH)
        .height_request(MIN_HEIGHT)
        .build();
    match std::env::var("WORKLOG_FONT").as_deref() {
        Ok("noto-sans") => window.add_css_class("noto-sans"),
        Ok("open-sans") | Err(_) => {}
        Ok(name) => eprintln!("Unknown Worklog font {name:?}, using open-sans"),
    }
    if wayland.is_some() && gtk::minor_version() < 24 {
        // Older GTK can request Wayland server decorations despite decorated(false).
        let titlebar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        titlebar.set_visible(false);
        window.set_titlebar(Some(&titlebar));
    }

    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("panel");
    window.set_child(Some(&panel));

    let handle = gtk::WindowHandle::new();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("heading");
    handle.set_child(Some(&header));
    panel.append(&handle);
    header.append(&worklog_mark());
    header.append(&gtk::Label::new(Some("Worklog")));
    let draft_status = gtk::Label::new(Some("✓ Draft saved"));
    draft_status.add_css_class("draft-status");
    draft_status.set_visible(false);
    header.append(&draft_status);
    let clear = gtk::Button::with_label("Clear");
    clear.add_css_class("clear");
    clear.set_tooltip_text(Some("Clear all fields and discard this draft"));
    clear.set_hexpand(true);
    clear.set_halign(gtk::Align::End);
    clear.set_focusable(false);
    header.append(&clear);
    let escape = gtk::Button::with_label("Esc");
    escape.add_css_class("escape");
    escape.set_tooltip_text(Some("Dismiss suggestions or close and keep draft"));
    escape.set_focusable(false);
    header.append(&escape);

    let journal = worklog::directory();
    let store = Store::new(&journal);
    let drafts = DraftFile::new(&journal);
    let restored = drafts.resume();
    let empty = Draft::default();
    let draft = restored.as_ref().unwrap_or(&empty);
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
        .propagate_natural_height(true)
        .vexpand(true)
        .build();
    let overlay = gtk::Overlay::new();
    overlay.add_css_class("editor");
    overlay.set_child(Some(&scroll));
    overlay.add_overlay(&placeholder);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&overlay);
    let hint = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    content.append(&hint);
    let tags = TagField::new(draft);
    let main = gtk::Overlay::new();
    main.set_child(Some(&content));
    main.add_overlay(&tags.popup);
    panel.append(&main);
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 13);
    footer.add_css_class("footer");
    panel.append(&footer);
    let date = field("Today", &draft.date, "x-office-calendar-symbolic");
    date.set_max_width_chars(10);
    date.set_width_request(141);
    date.set_tooltip_text(Some("YYYY-MM-DD, blank for today"));
    let save = gtk::Button::with_label("Save   ↵");
    save.add_css_class("save");
    footer.append(&tags.row);
    footer.append(&date);
    footer.append(&save);
    configure_height(&window, panel, scroll, &body);
    tags.popup.connect_visible_notify(glib::clone!(
        #[weak]
        hint,
        #[weak]
        save,
        move |popup| {
            hint.set_opacity(if popup.is_visible() { 0.0 } else { 1.0 });
            if !popup.is_visible() {
                save.set_label("Save   ↵");
            }
        }
    ));

    let buffer = body.buffer();
    // Keep soft wraps in the title. Only an explicit line break starts details.
    let title = gtk::TextTag::builder().scale(19.0 / 16.0).build();
    buffer.tag_table().add(&title);
    buffer.connect_changed(move |buffer| {
        let start = buffer.start_iter();
        buffer.remove_tag(&title, &start, &buffer.end_iter());
        if !start.ends_line() {
            let mut end = start;
            end.forward_to_line_end();
            buffer.apply_tag(&title, &start, &end);
        }
    });
    buffer.set_text(&draft.body);
    placeholder.set_visible(buffer.char_count() == 0);
    let editor = Rc::new(Editor {
        store,
        drafts,
        autosave: Cell::new(None),
        focus: Cell::new(draft.focus),
        body,
        tags,
        date,
        hint,
        draft_status,
        save: save.clone(),
        closing: Cell::new(false),
    });
    buffer.connect_changed(glib::clone!(
        #[weak]
        editor,
        move |buffer| {
            placeholder.set_visible(buffer.char_count() == 0);
            editor.refresh();
            editor.activity();
        }
    ));
    for entry in [&editor.tags.input, &editor.date] {
        entry.connect_changed(glib::clone!(
            #[weak]
            editor,
            move |_| {
                editor.refresh();
                editor.activity();
            }
        ));
    }
    window.connect_focus_widget_notify(glib::clone!(
        #[weak]
        editor,
        move |_| editor.refresh()
    ));
    clear.connect_clicked(glib::clone!(
        #[weak]
        editor,
        move |_| editor.clear()
    ));
    escape.connect_clicked(glib::clone!(
        #[weak]
        editor,
        move |_| editor.escape()
    ));
    save.connect_clicked(glib::clone!(
        #[weak]
        editor,
        move |_| editor.finish(Action::Save)
    ));
    // The window manager and focus loss can also close the window directly.
    window.connect_close_request(glib::clone!(
        #[weak]
        editor,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_| {
            if editor.closing.get() || editor.prepare_close(Action::Pause) {
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            }
        }
    ));
    window.connect_is_active_notify(glib::clone!(
        #[weak]
        editor,
        move |win| {
            if !win.is_active() && !editor.closing.get() {
                win.close();
            }
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    editor.restore_focus(draft);
    editor.refresh();
    if let Err(e) = restored {
        editor.message(&e, "problem");
    }
    // Include navigation and chip removals, which need not change an entry's text.
    let clicks = gtk::GestureClick::new();
    clicks.set_propagation_phase(gtk::PropagationPhase::Capture);
    clicks.connect_pressed(glib::clone!(
        #[weak]
        editor,
        move |_, _, _, _| editor.activity()
    ));
    window.add_controller(clicks);
    keys.connect_key_pressed(move |_, key, _, mods| {
        editor.activity();
        editor.key(key, mods)
    });
    window.add_controller(keys);
    window.present();
}
