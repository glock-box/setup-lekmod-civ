#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod custom;
mod gui;
mod installer;
mod manifest;
mod steam;
mod ui_check;

use crate::installer::{default_data_dir, install, uninstall, InstallRequest};
use crate::manifest::Manifest;
use crate::steam::detect_civ5_path;
use crate::ui_check::UiMode;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(windows)]
fn attach_parent_console_if_cli() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console_if_cli() {}

fn print_help() {
    println!(
        "LEKMOD & Lekmap Installer for Sid Meier's Civilization V (v{})

USAGE:
  lekmod-setup.exe                  Launch the graphical installer (default)
  lekmod-setup.exe [OPTIONS]        Run in CLI / silent mode

ACTIONS:
  --help, -h                        Show this help text
  --version, -V                     Print installer version
  --list                            List available LEKMOD and Lekmap versions
  --detect                          Detect Civilization V Steam path and exit
  --install                         Install or switch LEKMOD / Lekmap in CLI mode
  --uninstall                       Remove installer-managed files and restore backups

INSTALL OPTIONS:
  --civ5 <PATH>                     Path to Sid Meier's Civilization V folder
  --lekmod <ID|none>                LEKMOD version id (e.g. v35.4) or 'none'
  --lekmap <ID[,ID...]|none>        Comma-separated Lekmap ids (e.g. v6.3,v6.2) or 'none'
  --ui <auto|standard|eui>          UI configuration mode (default: auto)
  --skip-ui-check                   Skip running ui_check.bat / UI configuration
  --local-lekmod <ZIP>              Use a local LEKMOD zip instead of downloading
  --local-lekmap <SPEC>             Local Lekmap zip path (or id=path;id2=path2)
  --manifest <PATH>                 Override versions.json path
  --data-dir <PATH>                 Override state/backup/cache directory

CUSTOM MODPACK (optional, off by default):
  --custom-modpack <PATH|URL>       Also install a modpack from a local folder, a local ZIP,
                                    or an online http(s) URL to a ZIP
  --custom-modpack-target <dlc|maps>  Where to install it: dlc = Assets\\DLC (default),
                                    maps = Assets\\Maps

  WARNING: custom modpacks are not verified by this installer.
           Make sure you trust this source.",
        env!("CARGO_PKG_VERSION")
    );
}

fn parse_local_map_spec(spec: &str, selected_ids: &[String]) -> Result<HashMap<String, PathBuf>, String> {
    let mut out = HashMap::new();
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(out);
    }
    if !trimmed.contains('=') && selected_ids.len() == 1 {
        out.insert(selected_ids[0].clone(), PathBuf::from(trimmed));
        return Ok(out);
    }
    for part in trimmed.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("Invalid --local-lekmap entry '{part}' (expected id=path)"))?;
        out.insert(k.trim().to_string(), PathBuf::from(v.trim()));
    }
    Ok(out)
}

/// GUI failures are otherwise invisible (no console for a double-clicked exe); keep a copy on disk.
fn log_gui_error(msg: &str) {
    let dir = default_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("gui-error.log"))
    {
        use std::io::Write;
        let _ = writeln!(f, "{msg}");
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.is_empty() {
        let (manifest, source) = match Manifest::load(None) {
            Ok(v) => v,
            Err(e) => {
                attach_parent_console_if_cli();
                eprintln!("Error: {e}");
                return ExitCode::FAILURE;
            }
        };
        if let Err(e) = gui::run_gui(manifest, source, None) {
            attach_parent_console_if_cli();
            eprintln!("Error: {e}");
            log_gui_error(&e);
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    attach_parent_console_if_cli();

    let mut action = "";
    let mut civ5_path: Option<PathBuf> = None;
    let mut lekmod_arg: Option<String> = None;
    let mut lekmap_arg: Option<String> = None;
    let mut ui_mode = UiMode::Auto;
    let mut skip_ui_check = false;
    let mut local_lekmod: Option<PathBuf> = None;
    let mut local_lekmap_spec = String::new();
    let mut manifest_path: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut custom_modpack: Option<String> = None;
    let mut custom_target: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next_val = |idx: &mut usize, flag: &str| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };

        let res: Result<(), String> = match a {
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("lekmod-setup {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--list" => {
                action = "list";
                Ok(())
            }
            "--detect" => {
                action = "detect";
                Ok(())
            }
            "--install" => {
                action = "install";
                Ok(())
            }
            "--uninstall" => {
                action = "uninstall";
                Ok(())
            }
            "--gui" => {
                action = "gui";
                Ok(())
            }
            "--civ5" => next_val(&mut i, "--civ5").map(|v| civ5_path = Some(PathBuf::from(v))),
            "--lekmod" => next_val(&mut i, "--lekmod").map(|v| lekmod_arg = Some(v)),
            "--lekmap" => next_val(&mut i, "--lekmap").map(|v| lekmap_arg = Some(v)),
            "--ui" => next_val(&mut i, "--ui").and_then(|v| {
                ui_mode = UiMode::from_str_opt(&v)?;
                Ok(())
            }),
            "--skip-ui-check" => {
                skip_ui_check = true;
                Ok(())
            }
            "--local-lekmod" => {
                next_val(&mut i, "--local-lekmod").map(|v| local_lekmod = Some(PathBuf::from(v)))
            }
            "--local-lekmap" => {
                next_val(&mut i, "--local-lekmap").map(|v| local_lekmap_spec = v)
            }
            "--manifest" => {
                next_val(&mut i, "--manifest").map(|v| manifest_path = Some(PathBuf::from(v)))
            }
            "--data-dir" => {
                next_val(&mut i, "--data-dir").map(|v| data_dir = Some(PathBuf::from(v)))
            }
            "--custom-modpack" => next_val(&mut i, "--custom-modpack").map(|v| custom_modpack = Some(v)),
            "--custom-modpack-target" => {
                next_val(&mut i, "--custom-modpack-target").map(|v| custom_target = Some(v))
            }
            other => Err(format!("Unknown argument: {other} (try --help)")),
        };

        if let Err(e) = res {
            eprintln!("Error: {e}");
            return ExitCode::FAILURE;
        }
        i += 1;
    }

    if custom_target.is_some() && custom_modpack.is_none() {
        eprintln!("Error: --custom-modpack-target requires --custom-modpack.");
        return ExitCode::FAILURE;
    }
    let custom_req = match custom_modpack {
        Some(src) => {
            let target = match custom_target.as_deref() {
                Some(t) => match crate::custom::CustomTarget::parse(t) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("Error: {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => crate::custom::CustomTarget::Dlc,
            };
            Some(crate::custom::CustomModpackRequest { source: src, target })
        }
        None => None,
    };
    if custom_req.is_some() && action.is_empty() {
        action = "install";
    }

    let (manifest, source) = match Manifest::load(manifest_path.as_deref()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::FAILURE;
        }
    };

    match action {
        "gui" => match gui::run_gui(manifest, source, data_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::FAILURE
            }
        },
        "list" => {
            println!("Manifest: {source}");
            println!("LEKMOD versions:");
            for e in &manifest.lekmod {
                let def = if e.default { " [default]" } else { "" };
                println!("  {:<8} {} ({}){}", e.id, e.name, e.release_date, def);
            }
            println!("Lekmap packs:");
            for e in &manifest.lekmap {
                let def = if e.default { " [default]" } else { "" };
                println!("  {:<8} {} ({}){}", e.id, e.name, e.release_date, def);
            }
            ExitCode::SUCCESS
        }
        "detect" => match detect_civ5_path() {
            Some(p) => {
                println!("{}", p.display());
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Civilization V installation not found.");
                ExitCode::FAILURE
            }
        },
        "install" => {
            let civ5 = match civ5_path.or_else(detect_civ5_path) {
                Some(p) => p,
                None => {
                    eprintln!("Error: Civilization V not detected; pass --civ5 <PATH>.");
                    return ExitCode::FAILURE;
                }
            };
            let custom_only = custom_req.is_some();
            let lekmod_id = match lekmod_arg.as_deref() {
                Some(v) if v.eq_ignore_ascii_case("none") => None,
                Some(v) => Some(v.to_string()),
                None if custom_only => None,
                None => manifest.default_lekmod_id().map(|s| s.to_string()),
            };
            let (lekmap_ids, remove_lekmap) = match lekmap_arg.as_deref() {
                Some(v) if v.eq_ignore_ascii_case("none") => (Vec::new(), true),
                Some(v) => (
                    v.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                    false,
                ),
                None if custom_only => (Vec::new(), false),
                None => (manifest.default_lekmap_ids(), false),
            };
            let local_lekmap_zips = match parse_local_map_spec(&local_lekmap_spec, &lekmap_ids) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("Error: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let req = InstallRequest {
                civ5_path: civ5,
                lekmod_id,
                lekmap_ids,
                remove_lekmap,
                ui_mode,
                skip_ui_check,
                local_lekmod_zip: local_lekmod,
                local_lekmap_zips,
                data_dir: data_dir.unwrap_or_else(default_data_dir),
                custom_modpack: custom_req.clone(),
            };
            if let Some(ref c) = custom_req {
                println!("WARNING: installing custom modpack from {}", c.source);
                println!("WARNING: {}", crate::custom::TRUST_WARNING);
            }
            match install(&manifest, &req, &mut |line| println!("{line}")) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("Error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "uninstall" => {
            let dir = data_dir.unwrap_or_else(default_data_dir);
            match uninstall(civ5_path.as_deref(), &dir, &mut |line| println!("{line}")) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("Error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("Error: specify an action (--install, --uninstall, --detect, --list, or --help).");
            ExitCode::FAILURE
        }
    }
}
