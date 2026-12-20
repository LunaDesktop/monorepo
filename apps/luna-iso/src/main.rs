//! `luna-iso` — GUI kreatora dystrybucji oraz tryb headless dla procesu
//! uprzywilejowanego (`--build-plan`) i diagnostyki (`--detect`).

use std::path::Path;
use std::process::ExitCode;

use libluna_i18n::LunaI18n;

fn init_logging(verbose: bool, label: &str) {
    let log_file = luna_iso::logging::open_log_file(&luna_iso::logging::default_log_dir(), label);
    let _ = luna_iso::logging::init_logging(verbose, log_file.as_deref());
}

fn main() -> ExitCode {
    let runtime = luna_iso::i18n::from_config();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => match luna_iso::run_gui() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("luna-iso: {error}");
                ExitCode::FAILURE
            }
        },
        Some("--help") | Some("-h") => {
            print!("{}", luna_iso::i18n::usage(runtime.language_code()));
            ExitCode::SUCCESS
        }
        Some("--version") | Some("-V") => {
            println!("luna-iso {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--detect") => run_detect(&runtime),
        Some("--build-plan") => {
            let Some(path) = args.get(1) else {
                eprintln!(
                    "luna-iso: {}",
                    runtime.tr("--build-plan requires a JSON plan path")
                );
                return ExitCode::FAILURE;
            };
            let verbose = args.iter().any(|a| a == "--verbose");
            let dry_run_override = if args.iter().any(|a| a == "--dry-run") {
                Some(true)
            } else {
                None
            };
            init_logging(verbose, "build");
            match luna_iso::build::run_headless_plan(Path::new(path), dry_run_override) {
                Ok(_) => ExitCode::SUCCESS,
                Err(_error) => ExitCode::from(1),
            }
        }
        Some(other) => {
            let arg = format!("{other:?}");
            let message = runtime.tr_args("unknown argument: {arg}", &[("arg", &arg)]);
            eprintln!(
                "luna-iso: {message}\n\n{}",
                luna_iso::i18n::usage(runtime.language_code())
            );
            ExitCode::from(2)
        }
    }
}

fn run_detect(runtime: &LunaI18n) -> ExitCode {
    let root = Path::new("/");
    let facts = match luna_iso::system::detect_system(root) {
        Ok(facts) => facts,
        Err(error) => {
            let error = error.to_string();
            eprintln!(
                "{}",
                runtime.tr_args("Could not detect system: {error}", &[("error", &error)])
            );
            return ExitCode::FAILURE;
        }
    };
    let backends = luna_iso::packages::available_backends(root);
    let available: Vec<&str> = backends.iter().map(|b| b.backend_id.as_str()).collect();
    let report = serde_json::json!({
        "system": facts,
        "available_backends": available,
    });
    match serde_json::to_string_pretty(&report) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            let error = error.to_string();
            eprintln!(
                "{}",
                runtime.tr_args("Serialization error: {error}", &[("error", &error)])
            );
            ExitCode::FAILURE
        }
    }
}
