//! Automation tasks for the Toco Client workspace (`cargo xtask <cmd>`).

use std::env;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("check") => run_check(),
        Some(other) => {
            eprintln!("Unknown xtask command: {other}");
            print_usage();
            ExitCode::FAILURE
        }
        None => {
            print_usage();
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    eprintln!("Usage: cargo xtask <command>");
    eprintln!("Commands:");
    eprintln!("  check    Run fmt check, clippy (-D warnings), and workspace tests");
}

fn run_check() -> ExitCode {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let steps: &[(&str, &[&str])] = &[
        ("cargo fmt", &["fmt", "--all", "--", "--check"]),
        (
            "cargo clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("cargo test", &["test", "--workspace"]),
    ];

    for (label, step_args) in steps {
        println!("==> Running {label}...");
        let status = Command::new(&cargo).args(*step_args).status();
        match status {
            Ok(exit) if exit.success() => {}
            Ok(exit) => {
                eprintln!("Step '{label}' failed with status: {exit}");
                return ExitCode::FAILURE;
            }
            Err(err) => {
                eprintln!("Failed to execute '{label}': {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    println!("==> All workspace checks passed.");
    ExitCode::SUCCESS
}
