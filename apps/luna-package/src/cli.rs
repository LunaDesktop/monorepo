//! `luna-package` — uniwersalny launcher paczek (deb, rpm, Arch, AppImage, pag).
//!
//! Paczki są rozpakowywane do prywatnego rootfs (`~/.local/share/luna-package`)
//! i uruchamiane w sandboxie `bwrap`. Nic nie trafia do systemu gospodarza.
//!
//! Ten moduł to warstwa CLI; logikę współdzieli GUI (`luna-package-gui`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::bail;
use crate::error::{Error, Result};
use crate::format::Format;
use crate::{extract, metadata, registry, run, util};

const USAGE: &str = "\
luna-package — uruchamiaj paczki deb, rpm, Arch, AppImage, .pag oraz EXE/MSI (Wine)

Użycie:
  luna-package <komenda> [opcje]

Komendy:
  install <plik>...     rozpakuj paczkę do rejestru i utwórz launcher
  run <plik>            uruchom paczkę bez instalowania (w sandboxie)
  run --installed <ID>  uruchom paczkę z rejestru
  list                  pokaż zainstalowane paczki
  info <ID|nazwa>       szczegóły zainstalowanej paczki
  remove <ID|nazwa>     usuń paczkę z rejestru i jej launcher
  extract <plik>        tylko rozpakuj paczkę do katalogu
  help                  ta pomoc

Opcje ogólne:
  -h, --help            pomoc (także dla konkretnej komendy)
  -V, --version         wersja

Przykłady:
  luna-package run program.AppImage
  luna-package install hello_1.0_amd64.deb
  luna-package run --installed hello -- --wersja
  luna-package extract foo.rpm -o ./foo-root

Paczki są rozpakowywane do prywatnego katalogu i uruchamiane w sandboxie
bubblewrap; system gospodarza pozostaje nietknięty.
";

const INSTALL_USAGE: &str = "\
Użycie: luna-package install <plik>... [opcje]

Rozpakowuje paczkę do ~/.local/share/luna-package/<ID>/root i tworzy
launcher w ~/.local/bin. Nie instaluje niczego systemowo.

Opcje:
  -n, --name NAZWA      nadaj paczce własną nazwę (launcher i ID)
  --exec ŚCIEŻKA        wskaż program w paczce (dla AppImage z kilkoma programami)
  --no-menu             nie dodawaj wpisu do menu aplikacji (domyślnie dodawany)
  -f, --force           nadpisz istniejącą instalację o tym samym ID
  -h, --help            ta pomoc
";

const RUN_USAGE: &str = "\
Użycie: luna-package run <plik> [opcje] [-- <argumenty programu>]
        luna-package run --installed <ID> [opcje] [-- <argumenty programu>]

Uruchamia paczkę bez instalowania. Paczka jest rozpakowywana do cache
(~/.cache/luna-package) i uruchamiana w sandboxie bwrap. AppImage jest
uruchamiany bezpośrednio; z `--exec` zostaje rozpakowany i uruchomiony
wskazany program z jego wnętrza. Pliki EXE/MSI są uruchamiane przez Wine
z prywatnym prefiksem.

Opcje:
  --installed ID        uruchom paczkę z rejestru zamiast pliku
  --exec ŚCIEŻKA        wskaż program w paczce (np. /usr/bin/foo)
  --no-sandbox          uruchom bez bwrap (paczka widzi system gospodarza)
  --share-home          udostępnij prawdziwy katalog domowy
  --no-network          odetnij sieć w sandboxie
  --extract-and-run     AppImage: wymuś rozpakowanie (APPIMAGE_EXTRACT_AND_RUN)
  -h, --help            ta pomoc
";

const REMOVE_USAGE: &str = "\
Użycie: luna-package remove <ID|nazwa>...

Usuwa paczkę z rejestru razem z jej launcherm w ~/.local/bin.
";

const INFO_USAGE: &str = "\
Użycie: luna-package info <ID|nazwa>
";

const EXTRACT_USAGE: &str = "\
Użycie: luna-package extract <plik> [-o KATALOG]

Rozpakowuje zawartość paczki do katalogu (domyślnie <nazwa>-root obok pliku).
Nie tworzy launchera i nie uruchamia niczego.

Opcje:
  -o, --output KATALOG  katalog docelowy
  -h, --help            ta pomoc
";

/// Punkt wejścia CLI (wołany przez `main` i testy).
pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("luna-package: {err}");
            std::process::exit(1);
        }
    }
}

fn dispatch(args: &[String]) -> Result<i32> {
    let Some(command) = args.first() else {
        print!("{USAGE}");
        return Ok(0);
    };
    let rest = &args[1..];
    match command.as_str() {
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            Ok(0)
        }
        "-V" | "--version" | "version" => {
            println!("luna-package {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "install" => cmd_install(rest),
        "run" => cmd_run(rest),
        "list" | "ls" => cmd_list(rest),
        "remove" | "rm" | "uninstall" => cmd_remove(rest),
        "info" | "show" => cmd_info(rest),
        "extract" | "unpack" => cmd_extract(rest),
        other => Err(Error::new(format!(
            "nieznana komenda `{other}` (użyj `luna-package --help`)"
        ))),
    }
}

fn cmd_install(args: &[String]) -> Result<i32> {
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
                        .ok_or_else(|| Error::new("`--name` wymaga nazwy"))?,
                );
            }
            "-f" | "--force" => force = true,
            "--no-menu" => no_menu = true,
            "--exec" => {
                i += 1;
                exec = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| Error::new("`--exec` wymaga ścieżki programu"))?,
                );
            }
            "-h" | "--help" => {
                print!("{INSTALL_USAGE}");
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(Error::new(format!("nieznana opcja `{flag}`")));
            }
            file => files.push(PathBuf::from(file)),
        }
        i += 1;
    }

    if files.is_empty() {
        bail!("podaj przynajmniej jeden plik paczki");
    }
    if files.len() > 1 && name.is_some() {
        bail!("`--name` można podać tylko dla jednej paczki naraz");
    }
    if files.len() > 1 && exec.is_some() {
        bail!("`--exec` można podać tylko dla jednej paczki naraz");
    }

    for file in &files {
        if !file.is_file() {
            bail!("nie ma pliku {}", file.display());
        }
        let format = Format::detect(file);
        if !format.is_supported() {
            bail!(
                "nie rozpoznano formatu paczki: {} (obsługiwane: deb, rpm, Arch, AppImage, pag, exe, msi)",
                file.display()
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
            "Zainstalowano {} ({}) — ID: {}",
            installed.info.name, installed.info.format, installed.id
        );
        println!("  program:  {}", installed.info.executable);
        println!("  launcher: {}", installed.info.wrapper);
        println!("  root:     {}", installed.root.display());
    }

    if !path_contains(&user_bin_dir()) {
        eprintln!(
            "uwaga: {} nie jest w PATH — launchery mogą nie działać bez wpisu w PATH",
            user_bin_dir().display()
        );
    }
    Ok(0)
}

fn cmd_run(args: &[String]) -> Result<i32> {
    let mut installed: Option<String> = None;
    let mut file: Option<PathBuf> = None;
    let mut opts = run::RunOptions::default();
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
                        .ok_or_else(|| Error::new("`--installed` wymaga ID paczki"))?,
                );
            }
            "--exec" => {
                i += 1;
                opts.exec = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| Error::new("`--exec` wymaga ścieżki programu"))?,
                );
            }
            "--no-sandbox" => opts.no_sandbox = true,
            "--share-home" => opts.share_home = true,
            "--no-network" => opts.no_network = true,
            "--extract-and-run" => opts.extract_and_run = true,
            "-h" | "--help" => {
                print!("{RUN_USAGE}");
                return Ok(0);
            }
            other if other.starts_with('-') => {
                return Err(Error::new(format!("nieznana opcja `{other}`")));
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
            bail!("nie łącz `--installed` z plikiem paczki");
        }
        let package = registry::find(&query)?;
        return package.run(&program_args, &opts);
    }

    let Some(file) = file else {
        bail!("podaj plik paczki albo `--installed <ID>`");
    };
    if !file.is_file() {
        bail!("nie ma pliku {}", file.display());
    }
    let format = Format::detect(&file);
    if !format.is_supported() {
        bail!("nie rozpoznano formatu paczki: {}", file.display());
    }

    // Windows PE/MSI: uruchamiamy przez Wine z prywatnym prefixem.
    if matches!(format, Format::Exe | Format::Msi) {
        if opts.exec.is_some() {
            bail!("`--exec` nie dotyczy plików EXE/MSI");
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

fn cmd_list(args: &[String]) -> Result<i32> {
    if let Some(arg) = args.first() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("Użycie: luna-package list");
                return Ok(0);
            }
            flag => return Err(Error::new(format!("nieznana opcja `{flag}`"))),
        }
    }

    let packages = registry::list()?;
    if packages.is_empty() {
        println!("Brak zainstalowanych paczek (użyj `luna-package install <plik>`).");
        return Ok(0);
    }

    let header = ["ID", "NAZWA", "WERSJA", "FORMAT", "PROGRAM"];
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

fn cmd_info(args: &[String]) -> Result<i32> {
    let mut query: Option<&str> = None;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{INFO_USAGE}");
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(Error::new(format!("nieznana opcja `{flag}`")));
            }
            other => {
                if query.is_some() {
                    bail!("podaj tylko jedno ID albo nazwę");
                }
                query = Some(other);
            }
        }
    }
    let Some(query) = query else {
        bail!("podaj ID albo nazwę paczki");
    };

    let package = registry::find(query)?;
    println!("ID:        {}", package.id);
    println!("Nazwa:     {}", package.info.name);
    println!("Wersja:    {}", dash_if_empty(&package.info.version));
    println!("Format:    {}", package.info.format);
    println!("Źródło:    {}", dash_if_empty(&package.info.source));
    println!("Program:   {}", package.info.executable);
    println!("Launcher:  {}", dash_if_empty(&package.info.wrapper));
    println!("Root:      {}", package.root.display());
    if !package.info.wine_prefix.is_empty() {
        println!("Wine:      {}", package.info.wine_prefix);
    }
    if !package.info.menu.is_empty() {
        println!("Menu:      {}", package.info.menu);
    }
    Ok(0)
}

fn cmd_remove(args: &[String]) -> Result<i32> {
    let mut queries: Vec<&str> = Vec::new();
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{REMOVE_USAGE}");
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(Error::new(format!("nieznana opcja `{flag}`")));
            }
            other => queries.push(other),
        }
    }
    if queries.is_empty() {
        bail!("podaj ID albo nazwę paczki");
    }
    for query in queries {
        let package = registry::remove(query)?;
        println!(
            "Usunięto {} ({}) — {}",
            package.info.name,
            package.id,
            package.dir.display()
        );
    }
    Ok(0)
}

fn cmd_extract(args: &[String]) -> Result<i32> {
    let mut output: Option<PathBuf> = None;
    let mut file: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                output = Some(PathBuf::from(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| Error::new("`--output` wymaga katalogu"))?,
                ));
            }
            "-h" | "--help" => {
                print!("{EXTRACT_USAGE}");
                return Ok(0);
            }
            flag if flag.starts_with('-') => {
                return Err(Error::new(format!("nieznana opcja `{flag}`")));
            }
            other => {
                if file.is_some() {
                    bail!("podaj tylko jeden plik paczki");
                }
                file = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }

    let Some(file) = file else {
        bail!("podaj plik paczki");
    };
    if !file.is_file() {
        bail!("nie ma pliku {}", file.display());
    }
    let format = Format::detect(&file);
    if !format.is_supported() {
        bail!("nie rozpoznano formatu paczki: {}", file.display());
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
        "Rozpakowano {} ({}) do {}",
        file.display(),
        format.name(),
        destination.display()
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
    let meta =
        fs::metadata(source).map_err(|err| Error::new(format!("{}: {err}", source.display())))?;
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
