//! Native entry point and minimal CLI: launch the game directly from
//! `--assets` / installed data / cwd, or run headless `verify` and `install`.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

fn reexec_with_fontconfig(path: PathBuf, args: &[String]) {
    use std::os::unix::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("warning: could not locate this executable for FONTCONFIG_FILE");
        return;
    };
    let err = std::process::Command::new(exe)
        .args(args)
        .env("FONTCONFIG_FILE", path)
        .exec();
    eprintln!("warning: could not re-exec with FONTCONFIG_FILE: {err}");
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("Error: {message}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let mut explicit_assets: Option<PathBuf> = None;
    let mut i = 0;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "-h" | "--help" | "help" => {
                th095::installer::print_cli_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" | "version" => {
                th095::installer::print_cli_version();
                return ExitCode::SUCCESS;
            }
            "verify" => {
                let Some(source) = raw_args.get(i + 1) else {
                    eprintln!("Usage: th095 verify <DIR_OR_ZIP>");
                    return ExitCode::from(2);
                };
                return match th095::installer::verify_source(Path::new(source)) {
                    Ok(report) => {
                        th095::installer::print_verify_report(&report);
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                };
            }
            "install" => {
                let Some(source) = raw_args.get(i + 1) else {
                    th095::installer::print_missing_assets_help();
                    return ExitCode::from(2);
                };
                let paths = match th095::installer::user_install_paths() {
                    Ok(paths) => paths,
                    Err(e) => return fail(e),
                };
                return match th095::installer::install_from_source(Path::new(source), &paths) {
                    Ok(report) => {
                        th095::installer::print_install_report(&report);
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                };
            }
            "--assets" => {
                let Some(path) = raw_args.get(i + 1) else {
                    eprintln!("Usage: th095 --assets <DIR>");
                    return ExitCode::from(2);
                };
                explicit_assets = Some(PathBuf::from(path));
                i += 2;
                continue;
            }
            other if other.starts_with("--assets=") => {
                let value = &other["--assets=".len()..];
                if value.is_empty() {
                    eprintln!("Usage: th095 --assets <DIR>");
                    return ExitCode::from(2);
                }
                explicit_assets = Some(PathBuf::from(value));
                i += 1;
                continue;
            }
            other => {
                eprintln!("Unknown argument: {other}\n");
                th095::installer::print_cli_help();
                return ExitCode::from(2);
            }
        }
    }

    if let Some(dir) = &explicit_assets
        && is_zip(dir)
    {
        eprintln!(
            "{} is a .zip archive. Install it into ~/.local first:\n  th095 install {:?}",
            dir.display(),
            dir
        );
        return ExitCode::from(2);
    }

    let dir = match th095::startup::resolve_game_dir(explicit_assets.as_deref()) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("{e}");
            th095::installer::print_missing_assets_help();
            return ExitCode::from(2);
        }
    };
    let _ = std::fs::create_dir_all(dir.join("replay"));

    if let Some(path) = th095::platform::csd_font::configure(th095::app::WINDOW_TITLE) {
        reexec_with_fontconfig(path, &raw_args);
    }

    let logger = env_logger::Builder::from_default_env().build();
    let max = logger.filter();
    th095::crashlog::Tee::install(Box::new(logger), max);
    th095::crashlog::set_dir(Some(&dir));
    th095::crashlog::install_panic_hook();

    let settings = th095::settings::Settings::for_game(dir.clone());
    let source = th095::sources::Source::open(dir);
    if !source.has_archive() {
        eprintln!("th095.dat could not be opened in {}", source.dir.display());
        return ExitCode::FAILURE;
    }
    #[cfg(feature = "platform")]
    th095::app::run(source, settings);
    #[cfg(not(feature = "platform"))]
    {
        let _ = (source, settings);
        eprintln!(
            "th095 was built without the `platform` feature; rebuild with default features \
             or `--no-default-features --features gl`"
        );
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
