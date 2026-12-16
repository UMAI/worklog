mod appearance;
mod capture;
mod review;

use std::{env, process::ExitCode};

const USAGE: &str = "Usage: worklog [review [--demo]]\n       worklog capture\n       worklog path";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["review"] => review::run(false).into(),
        ["review", "--demo"] => review::run(true).into(),
        // Keep existing COSMIC shortcuts from the prototype working.
        ["capture"] | ["capture", "--gtk"] => capture::run().into(),
        ["path"] => {
            println!("{}", worklog::directory().display());
            ExitCode::SUCCESS
        }
        ["--help" | "-h"] | ["capture" | "review", "--help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
