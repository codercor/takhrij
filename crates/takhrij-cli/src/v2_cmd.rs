//! Shared bounded IO and CLI execution helpers for `ask-v2` and `verify-answer-v2`.
//!
//! Enforces exact V2 request/report byte limits and CLI exit codes:
//!   - request file bound: 256 KiB (read max + 1 bytes)
//!   - report file bound:  8 MiB  (read max + 1 bytes)
//!   - cannot read both `--request -` and `--file -` from stdin simultaneously
//!   - `ask-v2`: exit 0 on answered or abstained; exit 2 on invalid JSON/schema/IO
//!   - `verify-answer-v2`: exit 0 on ok; exit 1 on verified=false; exit 2 on invalid JSON/schema/IO

use std::fs;
use std::io::{self, Read};
use std::process::ExitCode;
use takhrij_core::TakhrijEngine;

pub const MAX_REQUEST_BYTES: u64 = 256 * 1024;
pub const MAX_REPORT_BYTES: u64 = 8 * 1024 * 1024;

pub fn read_bounded_utf8(path: &str, max_bytes: u64, label: &str) -> Result<String, String> {
    let reader: Box<dyn Read> = if path == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(fs::File::open(path).map_err(|e| format!("cannot open {label} '{path}': {e}"))?)
    };
    let mut buf = Vec::new();
    reader
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("cannot read {label}: {e}"))?;
    if buf.len() as u64 > max_bytes {
        return Err(format!("{label} exceeds limit of {max_bytes} bytes"));
    }
    String::from_utf8(buf).map_err(|e| format!("{label} is not valid UTF-8: {e}"))
}

pub fn run_ask_v2(engine: &TakhrijEngine, request_path: &str) -> ExitCode {
    let raw = match read_bounded_utf8(request_path, MAX_REQUEST_BYTES, "request") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    match engine.ask_v2_json(&raw) {
        Ok(report) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&report).expect("serialize v2 report")
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

pub fn run_verify_answer_v2(
    engine: &TakhrijEngine,
    request_path: &str,
    report_path: &str,
) -> ExitCode {
    if request_path == "-" && report_path == "-" {
        eprintln!("error: --request and --file cannot both be '-' (stdin)");
        return ExitCode::from(2);
    }
    let req_raw = match read_bounded_utf8(request_path, MAX_REQUEST_BYTES, "request") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let rep_raw = match read_bounded_utf8(report_path, MAX_REPORT_BYTES, "report") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    match engine.verify_answer_v2_json(&req_raw, &rep_raw) {
        Ok(result) => {
            println!(
                "{}",
                serde_json::to_string(&result).expect("serialize verify result v2")
            );
            if result.verified {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
