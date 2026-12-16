use gtk::prelude::*;

pub fn theme_css() -> &'static str {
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

pub fn set_font(window: &gtk::ApplicationWindow) {
    match std::env::var("WORKLOG_FONT").as_deref() {
        Ok("noto-sans") => window.add_css_class("noto-sans"),
        Ok("open-sans") | Err(_) => {}
        Ok(name) => eprintln!("Unknown Worklog font {name:?}, using open-sans"),
    }
}
