use gtk::{gdk, glib, prelude::*};
use std::{cell::Cell, rc::Rc, time::Duration};

// The first palette is the default. The order also defines keyboard cycling.
const THEMES: &[(&str, &str)] = &[
    ("Honey", include_str!("themes/honey.css")),
    ("Straw", include_str!("themes/straw.css")),
    ("Porcelain", include_str!("themes/porcelain.css")),
    ("Chalk", include_str!("themes/chalk.css")),
    ("Pewter", include_str!("themes/pewter.css")),
    ("Carbon", include_str!("themes/carbon.css")),
    ("Spruce", include_str!("themes/spruce.css")),
];

fn initial_theme() -> usize {
    let Ok(name) = std::env::var("WORKLOG_THEME") else {
        return 0;
    };
    THEMES
        .iter()
        .position(|(theme, _)| theme.eq_ignore_ascii_case(&name))
        .unwrap_or_else(|| {
            eprintln!("Unknown Worklog theme {name:?}, using honey");
            0
        })
}

pub fn style_window(window: &gtk::ApplicationWindow, header: &gtk::Box, css: &'static str) {
    set_font(window);
    let provider = gtk::CssProvider::new();
    let current = Cell::new(initial_theme());
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(window),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let apply = move |index: usize| {
        let (name, palette) = THEMES[index];
        provider.load_from_string(&[palette, css].concat());
        name
    };
    apply(current.get());

    let status = gtk::Label::new(None);
    status.add_css_class("theme-status");
    status.set_visible(false);
    header.append(&status);
    let timeout = Rc::new(Cell::new(None::<glib::SourceId>));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if modifiers & gtk::accelerator_get_default_mod_mask() != gdk::ModifierType::CONTROL_MASK {
            return glib::Propagation::Proceed;
        }
        let step = match key {
            gdk::Key::bracketleft => THEMES.len() - 1,
            gdk::Key::bracketright => 1,
            _ => return glib::Propagation::Proceed,
        };
        current.set((current.get() + step) % THEMES.len());
        status.set_text(apply(current.get()));
        status.set_visible(true);

        if let Some(timer) = timeout.take() {
            timer.remove();
        }
        let pending = timeout.clone();
        let status = status.clone();
        timeout.set(Some(glib::timeout_add_local_once(
            Duration::from_millis(1500),
            move || {
                pending.take();
                status.set_visible(false);
            },
        )));
        glib::Propagation::Stop
    });
    window.add_controller(keys);
}

pub fn worklog_mark() -> gtk::DrawingArea {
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

fn set_font(window: &gtk::ApplicationWindow) {
    match std::env::var("WORKLOG_FONT").as_deref() {
        Ok("noto-sans") => window.add_css_class("noto-sans"),
        Ok("open-sans") | Err(_) => {}
        Ok(name) => eprintln!("Unknown Worklog font {name:?}, using open-sans"),
    }
}
