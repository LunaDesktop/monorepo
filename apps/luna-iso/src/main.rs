//! `luna-iso` — GUI kreatora dystrybucji oraz tryb headless dla procesu
//! uprzywilejowanego (`--build-plan`) i diagnostyki (`--detect`).

use std::path::Path;
use std::process::ExitCode;

fn usage() -> &'static str {
    "Luna ISO — Advanced Linux Distribution Builder & Live ISO Creator

UŻYCIE:
  luna-iso                         uruchamia GUI (egui/eframe)
  luna-iso --detect                wypisuje wykryty system i backendy w JSON
  luna-iso --build-plan <plik>     wykonuje budowę headless z planu JSON
                                   (używane przez pkexec z GUI)
      --dry-run                    wymusza tryb dry-run dla planu
      --verbose                    szczegółowe logowanie tracing
  luna-iso --version
  luna-iso --help

BEZPIECZEŃSTWO:
  Plan budowy jest plikiem JSON 0600; proces headless uruchamia się jako root
  tylko przez pkexec. Operacje na systemie hosta są odrzucane przez walidację
  katalogów roboczych i ścieżek.
"
}

fn init_logging(verbose: bool, label: &str) {
    let log_file = luna_iso::logging::open_log_file(&luna_iso::logging::default_log_dir(), label);
    let _ = luna_iso::logging::init_logging(verbose, log_file.as_deref());
}

fn main() -> ExitCode {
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
            print!("{}", usage());
            ExitCode::SUCCESS
        }
        Some("--version") | Some("-V") => {
            println!("luna-iso {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--detect") => run_detect(),
        Some("--build-plan") => {
            let Some(path) = args.get(1) else {
                eprintln!("luna-iso: --build-plan wymaga ścieżki do planu JSON");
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
            eprintln!("luna-iso: nieznany argument {other:?}\n\n{}", usage());
            ExitCode::from(2)
        }
    }
}

fn run_detect() -> ExitCode {
    let root = Path::new("/");
    let facts = match luna_iso::system::detect_system(root) {
        Ok(facts) => facts,
        Err(error) => {
            eprintln!("nie można wykryć systemu: {error}");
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
            eprintln!("błąd serializacji: {error}");
            ExitCode::FAILURE
        }
    }
}
