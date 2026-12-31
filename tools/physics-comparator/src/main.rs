//! Physics comparator CLI (section 7.3 of `docs/PLANO_TOCO_NATIVO.md`).
//!
//! Compares `toco-sim` tick-by-tick against the numeric trace files in `tools/physics-traces/`.
//! Fails with a non-zero exit code if ANY scenario exceeds `0.0001` blocks of error over 200 ticks.
//!
//! Usage:
//! - `cargo run -p physics-comparator` — compares all trace files in `tools/physics-traces/`
//! - `cargo run -p physics-comparator -- --generate-baselines` — writes the 11 analytical 1.8.9 baseline traces

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use toco_sim::{MAX_ALLOWED_ERROR_BLOCKS, PhysicsTraceFile, build_all_standard_scenarios};

fn default_traces_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("physics-traces")
}

fn generate_baselines(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    for scenario in build_all_standard_scenarios() {
        let path = dir.join(format!("{}.json", scenario.name));
        let json = serde_json::to_string_pretty(&scenario)
            .map_err(|e| format!("failed to serialize {}: {e}", scenario.name))?;
        fs::write(&path, json).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    }
    println!(
        "Generated 11 numeric physics trace files in {}",
        dir.display()
    );
    Ok(())
}

fn run_comparison(dir: &Path) -> Result<bool, String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read traces dir {}: {e}", dir.display()))?;

    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("no trace .json files found in {}", dir.display()));
    }

    let mut all_passed = true;
    println!(
        "Toco Physics Comparator (criterion: max_error <= {:.4} blocks)",
        MAX_ALLOWED_ERROR_BLOCKS
    );
    println!("----------------------------------------------------------------");

    for path in &files {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let trace: PhysicsTraceFile = serde_json::from_str(&raw)
            .map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
        let report = trace.compare();
        let status = if report.passed { "PASS" } else { "FAIL" };
        println!(
            "[{status}] {:<12} ticks={:<4} max_err={:.8} worst_tick={:<3} ground_diff={} ({})",
            report.name,
            report.ticks_compared,
            report.max_error,
            report.worst_tick,
            report.ground_mismatches,
            trace.trace_source,
        );
        if !report.passed {
            all_passed = false;
        }
    }

    Ok(all_passed)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = default_traces_dir();

    if args.iter().any(|a| a == "--generate-baselines") {
        match generate_baselines(&dir) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Error: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    match run_comparison(&dir) {
        Ok(true) => {
            println!("==> All physics comparator scenarios PASSED.");
            ExitCode::SUCCESS
        }
        Ok(false) => {
            eprintln!("==> Physics comparator FAILED.");
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_recorded_physics_traces_pass_comparator() {
        let dir = default_traces_dir();
        let res = run_comparison(&dir);
        assert_eq!(res, Ok(true));
    }
}
