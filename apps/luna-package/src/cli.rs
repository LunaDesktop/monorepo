//! `luna-package` — uniwersalny launcher paczek (deb, rpm, Arch, AppImage, pag).
//!
//! Paczki są rozpakowywane do prywatnego rootfs (`~/.local/share/luna-package`)
//! i uruchamiane w sandboxie `bwrap`. Nic nie trafia do systemu gospodarza.
//!
//! Ten moduł to warstwa CLI; logikę współdzieli GUI (`luna-package-gui`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use libluna_i18n::LunaI18n;

use crate::bail;
use crate::error::Result;
use crate::format::Format;
use crate::{extract, metadata, registry, run, util};

const HELP_EN: &str = include_str!("../i18n/help/en.txt");
const HELP_PL: &str = include_str!("../i18n/help/pl.txt");
const HELP_DE: &str = include_str!("../i18n/help/de.txt");

fn help_text(i18n: &LunaI18n, topic: &str) -> &'static str {
    let all = match i18n.language_code() {
        "pl" => HELP_PL,
        "de" => HELP_DE,
        _ => HELP_EN,
    };
    let marker = format!("### {topic}\n");
    let Some(start) = all.find(&marker).map(|index| index + marker.len()) else {
        return "";
    };
    let rest = &all[start..];
    let end = rest.find("\n### ").unwrap_or(rest.len());
    rest[..end].trim_end_matches('\n')
}

fn t(i18n: &LunaI18n, key: &str) -> String {
    i18n.tr(key).to_owned()
}

fn targs(i18n: &LunaI18n, key: &str, args: &[(&str, &str)]) -> String {
    i18n.tr_args(key, args)
}

/// Punkt wejścia CLI (wołany przez `main` i testy).
pub fn run() {
    let i18n = crate::i18n::from_config();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args, &i18n) {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("luna-package: {}", err.localized(&i18n));
            std::process::exit(1);
        }
    }
}

fn dispatch(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    let Some(command) = args.first() else {
        println!("{}", help_text(i18n, "usage"));
        return Ok(0);
    };
    let rest = &args[1..];
    match command.as_str() {
        "-h" | "--help" | "help" => {
            println!("{}", help_text(i18n, "usage"));
            Ok(0)
        }
        "-V" | "--version" | "version" => {
            println!("luna-package {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "install" => cmd_install(rest, i18n),
        "run" => cmd_run(rest, i18n),
        "list" | "ls" => cmd_list(rest, i18n),
        "remove" | "rm" | "uninstall" => cmd_remove(rest, i18n),
        "info" | "show" => cmd_info(rest, i18n),
        "extract" | "unpack" => cmd_extract(rest, i18n),
        other => Err(crate::err!(
            "unknown command `{other}` (use `luna-package --help`)",
            other = other
        )),
    }
}

fn cmd_install(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    let mut name: Option<String> = None;
    let mut force = false;
    let mut no_menu = false;
    let mut exec: Option<String> = None;
    let mut files: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-n" | "--name" => {
                i += 1;
                name = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| crate::err!("`--name` requires a name"))?,
                );
            }
            "-f" | "--force" => force = true,
            "--no-menu" => no_menu = true,
            "--exec" => {
                i += 1;
                exec = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| crate::err!("`--exec` requires a program path"))?,
                );
            }
            "-h" | "--help" => {
                println!("{}", help_text(i18n, "install"));
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(crate::err!("unknown option `{flag}`", flag = flag));
            }
            file => files.push(PathBuf::from(file)),
        }
        i += 1;
    }

    if files.is_empty() {
        bail!("provide at least one package file");
    }
    if files.len() > 1 && name.is_some() {
        bail!("`--name` can only be given for one package at a time");
    }
    if files.len() > 1 && exec.is_some() {
        bail!("`--exec` can only be given for one package at a time");
    }

    for file in &files {
        if !file.is_file() {
            bail!("file not found: {path}", path = file.display());
        }
        let format = Format::detect(file);
        if !format.is_supported() {
            bail!(
                "unrecognized package format: {path} (supported: deb, rpm, Arch, AppImage, pag, exe, msi)",
                path = file.display()
            );
        }
        let meta = metadata::read(file, format);
        let installed = registry::install(
            file,
            format,
            &meta,
            force,
            name.as_deref(),
            exec.as_deref(),
            !no_menu,
        )?;
        println!(
            "{}",
            targs(
                i18n,
                "Installed {name} ({format}) — ID: {id}",
                &[
                    ("name", &installed.info.name),
                    ("format", &installed.info.format),
                    ("id", &installed.id),
                ]
            )
        );
        println!(
            "  {:<9} {}",
            format!("{}:", t(i18n, "Program")),
            installed.info.executable
        );
        println!(
            "  {:<9} {}",
            format!("{}:", t(i18n, "Launcher")),
            installed.info.wrapper
        );
        println!(
            "  {:<9} {}",
            format!("{}:", t(i18n, "Root")),
            installed.root.display()
        );
    }

    let bin_dir = user_bin_dir();
    if !path_contains(&bin_dir) {
        eprintln!(
            "{}",
            targs(
                i18n,
                "warning: {dir} is not in PATH — launchers may not work without a PATH entry",
                &[("dir", &bin_dir.display().to_string())]
            )
        );
    }
    Ok(0)
}

fn cmd_run(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    let mut installed: Option<String> = None;
    let mut file: Option<PathBuf> = None;
    let mut opts = run::RunOptions::default();
    opts.language = Some(i18n.language_code().to_owned());
    let mut program_args: Vec<String> = Vec::new();
    let mut after_separator = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if after_separator {
            program_args.push(arg.clone());
            i += 1;
            continue;
        }
        match arg.as_str() {
            "--" => after_separator = true,
            "--installed" => {
                i += 1;
                installed = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| crate::err!("`--installed` requires a package ID"))?,
                );
            }
            "--exec" => {
                i += 1;
                opts.exec = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| crate::err!("`--exec` requires a program path"))?,
                );
            }
            "--no-sandbox" => opts.no_sandbox = true,
            "--share-home" => opts.share_home = true,
            "--no-network" => opts.no_network = true,
            "--extract-and-run" => opts.extract_and_run = true,
            "-h" | "--help" => {
                println!("{}", help_text(i18n, "run"));
                return Ok(0);
            }
            other if other.starts_with('-') => {
                return Err(crate::err!("unknown option `{flag}`", flag = other));
            }
            other => {
                if installed.is_some() {
                    program_args.push(other.to_owned());
                } else if file.is_none() {
                    file = Some(PathBuf::from(other));
                } else {
                    program_args.push(other.to_owned());
                }
            }
        }
        i += 1;
    }

    if let Some(query) = installed {
        if file.is_some() {
            bail!("do not combine `--installed` with a package file");
        }
        let package = registry::find(&query)?;
        return package.run(&program_args, &opts);
    }

    let Some(file) = file else {
        bail!("provide a package file or `--installed <ID>`");
    };
    if !file.is_file() {
        bail!("file not found: {path}", path = file.display());
    }
    let format = Format::detect(&file);
    if !format.is_supported() {
        bail!("unrecognized package format: {path}", path = file.display());
    }

    // Windows PE/MSI: uruchamiamy przez Wine z prywatnym prefixem.
    if matches!(format, Format::Exe | Format::Msi) {
        if opts.exec.is_some() {
            bail!("`--exec` does not apply to EXE/MSI files");
        }
        let prefix = run::wine_prefix_for(&file)?;
        return run::run_wine(&file, &prefix, format, &program_args);
    }

    // AppImage jest samowystarczalny — uruchamiamy go wprost. Wyjątek: `--exec`,
    // który wskazuje konkretny program z wnętrza (AppImage z kilkoma programami).
    if format == Format::AppImage && opts.exec.is_none() {
        return run::run_appimage(&file, &program_args, &opts);
    }

    let (base, private_home) = run::ephemeral_state(&file)?;
    let home = if opts.share_home {
        run::host_home()?
    } else {
        private_home
    };
    let root = base.join("root");
    prepare_run_root(&file, format, &base, &root)?;

    let package_name = util::name_from_filename(&file);
    let exec = run::find_executable(&root, opts.exec.as_deref(), &package_name)?;
    let context = run::RunContext {
        root: &root,
        exec: &exec,
        home: &home,
        rootfs: false,
        opts: &opts,
    };
    run::run_in_context(&context, &program_args)
}

fn cmd_list(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    if let Some(arg) = args.first() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", t(i18n, "Use: luna-package list"));
                return Ok(0);
            }
            flag => return Err(crate::err!("unknown option `{flag}`", flag = flag)),
        }
    }

    let packages = registry::list()?;
    if packages.is_empty() {
        println!(
            "{}",
            t(
                i18n,
                "No installed packages (use `luna-package install <file>`)."
            )
        );
        return Ok(0);
    }

    let header_cells = [
        "ID".to_owned(),
        t(i18n, "Name").to_uppercase(),
        t(i18n, "Version").to_uppercase(),
        t(i18n, "Format").to_uppercase(),
        t(i18n, "Program").to_uppercase(),
    ];
    let header: Vec<&str> = header_cells.iter().map(String::as_str).collect();
    let rows: Vec<Vec<String>> = packages
        .iter()
        .map(|package| {
            vec![
                package.id.clone(),
                package.info.name.clone(),
                dash_if_empty(&package.info.version),
                package.info.format.clone(),
                package.info.executable.clone(),
            ]
        })
        .collect();
    print_table(&header, &rows);
    Ok(0)
}

fn print_field(label: String, value: impl std::fmt::Display) {
    println!("{:<9}{}", format!("{label}:"), value);
}

fn cmd_info(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    let mut query: Option<&str> = None;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", help_text(i18n, "info"));
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(crate::err!("unknown option `{flag}`", flag = flag));
            }
            other => {
                if query.is_some() {
                    bail!("provide only one ID or name");
                }
                query = Some(other);
            }
        }
    }
    let Some(query) = query else {
        bail!("provide a package ID or name");
    };

    let package = registry::find(query)?;
    print_field("ID".to_owned(), &package.id);
    print_field(t(i18n, "Name"), &package.info.name);
    print_field(t(i18n, "Version"), dash_if_empty(&package.info.version));
    print_field(t(i18n, "Format"), &package.info.format);
    print_field(t(i18n, "Source"), dash_if_empty(&package.info.source));
    print_field(t(i18n, "Program"), &package.info.executable);
    print_field(t(i18n, "Launcher"), dash_if_empty(&package.info.wrapper));
    print_field(t(i18n, "Root"), package.root.display());
    if !package.info.wine_prefix.is_empty() {
        print_field(t(i18n, "Wine"), &package.info.wine_prefix);
    }
    if !package.info.menu.is_empty() {
        print_field(t(i18n, "Menu"), &package.info.menu);
    }
    Ok(0)
}

fn cmd_remove(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    let mut queries: Vec<&str> = Vec::new();
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", help_text(i18n, "remove"));
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(crate::err!("unknown option `{flag}`", flag = flag));
            }
            other => queries.push(other),
        }
    }
    if queries.is_empty() {
        bail!("provide a package ID or name");
    }
    for query in queries {
        let package = registry::remove(query)?;
        println!(
            "{}",
            targs(
                i18n,
                "Removed {name} ({id}) — {dir}",
                &[
                    ("name", &package.info.name),
                    ("id", &package.id),
                    ("dir", &package.dir.display().to_string()),
                ]
            )
        );
    }
    Ok(0)
}

fn cmd_extract(args: &[String], i18n: &LunaI18n) -> Result<i32> {
    let mut output: Option<PathBuf> = None;
    let mut file: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                output =
                    Some(PathBuf::from(args.get(i).cloned().ok_or_else(|| {
                        crate::err!("`--output` requires a directory")
                    })?));
            }
            "-h" | "--help" => {
                println!("{}", help_text(i18n, "extract"));
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(crate::err!("unknown option `{flag}`", flag = flag));
            }
            other => {
                if file.is_some() {
                    bail!("provide only one package file");
                }
                file = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }

    let Some(file) = file else {
        bail!("provide a package file");
    };
    if !file.is_file() {
        bail!("file not found: {path}", path = file.display());
    }
    let format = Format::detect(&file);
    if !format.is_supported() {
        bail!("unrecognized package format: {path}", path = file.display());
    }

    let destination = output.unwrap_or_else(|| {
        let stem = util::name_from_filename(&file);
        file.parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("{stem}-root"))
    });
    fs::create_dir_all(&destination)?;
    extract::extract_to(&file, format, &destination)?;
    println!(
        "{}",
        targs(
            i18n,
            "Extracted {file} ({format}) to {dest}",
            &[
                ("file", &file.display().to_string()),
                ("format", format.name()),
                ("dest", &destination.display().to_string()),
            ]
        )
    );
    Ok(0)
}

/// Ekstrahuje paczkę do cache przy pierwszym uruchomieniu (i po zmianie pliku).
fn prepare_run_root(source: &Path, format: Format, base: &Path, root: &Path) -> Result<()> {
    let stamp_path = base.join("source.stamp");
    let stamp = source_stamp(source)?;
    if root.is_dir()
        && fs::read_to_string(&stamp_path)
            .map(|saved| saved.trim() == stamp)
            .unwrap_or(false)
    {
        return Ok(());
    }

    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root)?;
    extract::extract_to(source, format, root)?;
    fs::write(&stamp_path, stamp)?;
    Ok(())
}

/// Rozmiar i czas modyfikacji pliku — tanie „czy paczka się zmieniła?”.
fn source_stamp(source: &Path) -> Result<String> {
    let meta = fs::metadata(source)
        .map_err(|err| crate::err!("{path}: {err}", path = source.display(), err = err))?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    Ok(format!("{}:{modified}", meta.len()))
}

fn user_bin_dir() -> PathBuf {
    util::home_dir()
        .map(|home| home.join(".local/bin"))
        .unwrap_or_else(|| PathBuf::from(".local/bin"))
}

fn path_contains(dir: &Path) -> bool {
    std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).any(|entry| entry == dir))
        .unwrap_or(false)
}

fn dash_if_empty(value: &str) -> String {
    if value.is_empty() {
        "-".to_owned()
    } else {
        value.to_owned()
    }
}

/// Prosta tabela z wyrównanymi kolumnami (bez zależności).
fn print_table(header: &[&str], rows: &[Vec<String>]) {
    let mut widths: Vec<usize> = header.iter().map(|cell| cell.chars().count()).collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if index < widths.len() {
                widths[index] = widths[index].max(cell.chars().count());
            }
        }
    }

    let line = |cells: &[String]| {
        let mut out = String::new();
        for (index, cell) in cells.iter().enumerate() {
            if index > 0 {
                out.push_str("  ");
            }
            out.push_str(cell);
            if index + 1 < cells.len() && index < widths.len() {
                let padding = widths[index].saturating_sub(cell.chars().count());
                out.push_str(&" ".repeat(padding));
            }
        }
        out
    };

    let header_row: Vec<String> = header.iter().map(|cell| (*cell).to_owned()).collect();
    println!("{}", line(&header_row));
    for row in rows {
        println!("{}", line(row));
    }
}
