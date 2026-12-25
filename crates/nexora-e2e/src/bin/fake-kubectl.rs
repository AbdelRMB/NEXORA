//! A `kubectl` that knows two contexts, for the end-to-end tests.

#![allow(clippy::print_stdout, clippy::print_stderr, reason = "a program of the tests")]

use std::process::ExitCode;

const PODS: &str = "\
shop web-7d9f8 Running <none> <none> 2026-01-10T10:00:00Z node-a web,proxy true,true 0,0 <none>
shop api-5c6b7 Running <none> <none> 2026-01-10T10:00:00Z node-b api false 12 CrashLoopBackOff
shop import-xk2 Pending <none> <none> 2026-01-10T10:00:00Z node-b import false 0 ContainerCreating
jobs cleanup-28 Succeeded <none> <none> 2026-01-10T10:00:00Z node-a cleanup false 0 <none>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |arg: &str| args.iter().any(|a| a == arg);
    let words: Vec<&str> = args.iter().map(String::as_str).take(2).collect();
    match words.as_slice() {
        ["config", "get-contexts"] => println!("staging\nproduction"),
        ["config", "current-context"] => println!("staging"),
        ["get", "pods"] if has("--context=staging") => println!("{PODS}"),
        ["logs", _] if has("--previous=true") => println!("panic: no database"),
        ["logs", _] => println!("listening on :8080\nGET /health 200"),
        _ => {
            eprintln!("Unable to connect to the server: dial tcp 10.0.0.1:443: i/o timeout");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
