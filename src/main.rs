mod capture;

use std::{env, process::ExitCode};

const USAGE: &str = "Usage: worklog capture\n       worklog path";

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        // Keep existing COSMIC shortcuts from the prototype working.
        ["capture"] | ["capture", "--gtk"] => capture::run().into(),
        ["path"] => {
            println!("{}", worklog::directory().join("captures.jsonl").display());
            ExitCode::SUCCESS
        }
        ["--help" | "-h"] | ["capture", "--help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
