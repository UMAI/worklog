mod appearance;
mod capture;
mod review;

use std::{env, process::ExitCode};

const USAGE: &str =
    "Usage: worklog [review [--demo [--entries N]]]\n       worklog capture\n       worklog path";

fn main() -> ExitCode {
    // SAFETY: set the default before GTK or any worker threads start.
    // Preserve an explicit renderer override for either window.
    unsafe { gtk::glib::setenv("GSK_RENDERER", "cairo", false) }.expect("setting the GTK renderer");
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] | ["capture" | "review", "--help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        [] => review::run(review::Source::Journal).into(),
        ["review", options @ ..] => match review::Source::parse(options) {
            Some(source) => review::run(source).into(),
            None => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        },
        // Keep existing COSMIC shortcuts from the prototype working.
        ["capture"] | ["capture", "--gtk"] => capture::run().into(),
        ["path"] => {
            println!("{}", worklog::directory().display());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
