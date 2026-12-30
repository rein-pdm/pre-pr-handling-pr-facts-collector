//! Print one JSON line with the read-only facts of a pull request, for rein pr-handling.
//!
//! Usage: pre-pr-handling-pr-facts-collector <pr-url | owner/repo#N> [branch]
mod facts;
mod pr_ref;
mod run;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(pr) = args.first().and_then(|arg| pr_ref::parse(arg)) else {
        eprintln!("usage: pre-pr-handling-pr-facts-collector <pr-url | owner/repo#N> [branch]");
        return ExitCode::from(2);
    };
    let paths = facts::Paths::from_env();
    let json = if args.get(1).map(String::as_str) == Some("branch") {
        serde_json::to_string(&facts::branch_facts(&pr, &paths))
    } else {
        serde_json::to_string(&facts::pr_facts(&pr, &paths))
    };
    println!("{}", json.expect("facts hold only plain JSON values"));
    ExitCode::SUCCESS
}
