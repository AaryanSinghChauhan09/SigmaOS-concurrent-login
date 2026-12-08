#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-concurrent — concurrent login audit CLI.
//!
//! Usage: sigmaos-concurrent [check|storm N]

use concurrent_login as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: sigmaos-concurrent <check|storm> [threshold]");
        return ExitCode::from(2);
    }
    let sessions = match lib::list_sessions() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    match args[1].as_str() {
        "check" => {
            println!("{} session(s)", sessions.len());
            let cu = lib::concurrent_users(&sessions);
            for (u, n) in &cu {
                println!("CONCURRENT: {u} has {n} sessions");
            }
            let sc = lib::seat_conflicts(&sessions);
            for (seat, users) in &sc {
                println!("SEAT CONFLICT: {seat} shared by {}", users.join(", "));
            }
            let remote = lib::remote_sessions(&sessions);
            println!("remote (sshd) sessions: {remote}");
            if cu.is_empty() && sc.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "storm" => {
            let t: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
            if lib::storm_check(&sessions, t) {
                println!("STORM: {} sessions > threshold {t}", sessions.len());
                ExitCode::FAILURE
            } else {
                println!("{} sessions ≤ {t} — ok", sessions.len());
                ExitCode::SUCCESS
            }
        }
        _ => {
            eprintln!("usage: sigmaos-concurrent <check|storm> [threshold]");
            ExitCode::from(2)
        }
    }
}
