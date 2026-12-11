use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use crate::exec;

pub fn cmd_which(args: &[String]) -> ExitCode {
    let mut show_all = false;
    let mut names = Vec::new();
    for arg in args {
        if arg == "-a" || arg == "--all" {
            show_all = true;
        } else if arg == "--help" {
            println!("Usage: which [-a] <command...>");
            return ExitCode::SUCCESS;
        } else {
            names.push(arg.as_str());
        }
    }
    if names.is_empty() {
        eprintln!("Usage: which [-a] <command...>");
        return ExitCode::from(2);
    }

    let mut all_found = true;
    for name in names {
        let matches = find_in_path(name, show_all);
        if matches.is_empty() {
            eprintln!("which: no {name} in PATH");
            all_found = false;
        } else {
            for p in matches {
                println!("{}", p.display());
            }
        }
    }
    if all_found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

pub fn cmd_nano(args: &[String]) -> ExitCode {
    #[cfg(windows)]
    if args.first().map(String::as_str) == Some("--notepad") {
        return exec::run_command("notepad.exe", &args[1..]);
    }

    if let Some(real_nano) = locate_real_nano() {
        let program = real_nano.to_string_lossy().into_owned();
        return exec::run_command(&program, args);
    }

    #[cfg(windows)]
    {
        eprintln!("nano: GNU nano.exe was not found on this machine.");
        eprintln!("Install it once with one of:");
        eprintln!("  winget install GNU.Nano");
        eprintln!("  winget install Git.Git   (includes Git\\usr\\bin\\nano.exe)");
        eprintln!("Or open the file with Notepad: nano --notepad <file>");
    }
    #[cfg(not(windows))]
    {
        eprintln!("nano: 'nano' was not found in PATH.");
    }
    ExitCode::from(127)
}

fn locate_real_nano() -> Option<PathBuf> {
    let self_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));

    // 1. Tìm trong PATH nhưng bỏ qua thư mục chứa chính bin-pacher để không gọi đệ quy.
    for candidate in find_in_path("nano", true) {
        if is_in_same_dir(&candidate, self_dir.as_deref()) {
            continue;
        }
        return Some(candidate);
    }

    // 2. Trên Windows, tự tìm GNU nano đi kèm Git for Windows / MSYS2 / Scoop / Chocolatey.
    #[cfg(windows)]
    {
        for candidate in windows_nano_candidates() {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn is_in_same_dir(candidate: &Path, self_dir: Option<&Path>) -> bool {
    let (Some(cand_dir), Some(own_dir)) = (candidate.parent(), self_dir) else {
        return false;
    };
    match (cand_dir.canonicalize(), own_dir.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => cand_dir == own_dir,
    }
}

#[cfg(windows)]
fn windows_nano_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = env::var_os(env_key) {
            out.push(PathBuf::from(base).join("Git").join("usr").join("bin").join("nano.exe"));
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        out.push(
            PathBuf::from(local)
                .join("Programs")
                .join("Git")
                .join("usr")
                .join("bin")
                .join("nano.exe"),
        );
    }
    if let Some(home) = env::var_os("USERPROFILE") {
        let home = PathBuf::from(home);
        out.push(home.join("scoop").join("shims").join("nano.exe"));
        out.push(
            home.join("scoop")
                .join("apps")
                .join("git")
                .join("current")
                .join("usr")
                .join("bin")
                .join("nano.exe"),
        );
    }
    out.push(PathBuf::from(r"C:\msys64\usr\bin\nano.exe"));
    out.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin\nano.exe"));
    out
}

pub(crate) fn find_in_path(name: &str, find_all: bool) -> Vec<PathBuf> {
    let direct = Path::new(name);
    if direct.components().count() > 1 {
        return if is_executable_file(direct) {
            vec![direct.to_path_buf()]
        } else {
            Vec::new()
        };
    }

    let Some(path_var) = env::var_os("PATH") else {
        return Vec::new();
    };
    let exts = executable_extensions(name);
    let mut results = Vec::new();

    for dir in env::split_paths(&path_var) {
        for ext in &exts {
            let candidate = if ext.is_empty() {
                dir.join(name)
            } else {
                dir.join(format!("{name}{ext}"))
            };
            if is_executable_file(&candidate) {
                results.push(candidate);
                if !find_all {
                    return results;
                }
            }
        }
    }
    results
}

#[cfg(windows)]
fn executable_extensions(name: &str) -> Vec<String> {
    if Path::new(name).extension().is_some() {
        return vec![String::new()];
    }
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    pathext
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

#[cfg(not(windows))]
fn executable_extensions(_name: &str) -> Vec<String> {
    vec![String::new()]
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}
