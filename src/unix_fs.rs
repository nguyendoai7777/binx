use std::env;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub fn cmd_pwd(args: &[String]) -> ExitCode {
    let physical = args.iter().any(|a| a == "-P" || a == "--physical");
    match env::current_dir() {
        Ok(dir) => {
            let out = if physical {
                dir.canonicalize().unwrap_or(dir)
            } else {
                dir
            };
            println!("{}", display_clean_path(&out));
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("pwd: {err}");
            ExitCode::from(1)
        }
    }
}

pub fn cmd_rm(args: &[String]) -> ExitCode {
    let mut recursive = false;
    let mut force = false;
    let mut verbose = false;
    let mut empty_dir = false;
    let mut targets = Vec::new();
    let mut end_opts = false;

    for arg in args {
        if !end_opts && arg == "--" {
            end_opts = true;
            continue;
        }
        if !end_opts && arg.starts_with("--") {
            match arg.as_str() {
                "--recursive" => recursive = true,
                "--force" => force = true,
                "--verbose" => verbose = true,
                "--dir" => empty_dir = true,
                "--help" => {
                    println!("Usage: rm [-rRfvd] [--] <path...>");
                    return ExitCode::SUCCESS;
                }
                other => {
                    eprintln!("rm: unrecognized option '{other}'");
                    return ExitCode::from(2);
                }
            }
            continue;
        }
        if !end_opts && arg.starts_with('-') && arg.len() > 1 {
            for ch in arg[1..].chars() {
                match ch {
                    'r' | 'R' => recursive = true,
                    'f' => force = true,
                    'v' => verbose = true,
                    'd' => empty_dir = true,
                    'i' => {}
                    _ => {
                        eprintln!("rm: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
            continue;
        }
        targets.push(arg.as_str());
    }

    if targets.is_empty() {
        if force {
            return ExitCode::SUCCESS;
        }
        eprintln!("rm: missing operand");
        return ExitCode::from(1);
    }

    let mut had_error = false;
    for raw in targets {
        let path = Path::new(raw);
        if is_dangerous_root(path) {
            eprintln!("rm: refusing to remove root path '{raw}'");
            had_error = true;
            continue;
        }
        if let Err(err) = remove_target(path, recursive, force, empty_dir, verbose)
            && !(force && err.kind() == io::ErrorKind::NotFound)
        {
            eprintln!("rm: cannot remove '{raw}': {err}");
            had_error = true;
        }
    }

    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn is_dangerous_root(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let trimmed = s.trim();
    if trimmed == "/" || trimmed == "\\" || trimmed == "." || trimmed == ".." {
        return true;
    }
    // Chặn gốc ổ đĩa Windows dạng "C:\", "C:/", "C:"
    let bytes = trimmed.as_bytes();
    bytes.len() <= 3
        && bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/')
}

fn remove_target(
    path: &Path,
    recursive: bool,
    force: bool,
    empty_dir: bool,
    verbose: bool,
) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        if recursive {
            if force {
                clear_readonly_recursive(path);
            }
            fs::remove_dir_all(path)?;
        } else if empty_dir {
            fs::remove_dir(path)?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                "is a directory (use -r to remove recursively)",
            ));
        }
    } else {
        if force {
            clear_readonly(path);
        }
        fs::remove_file(path)?;
    }
    if verbose {
        println!("removed '{}'", path.display());
    }
    Ok(())
}

fn clear_readonly(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    let mut perms = meta.permissions();
    if !perms.readonly() {
        return;
    }
    #[cfg(unix)]
    {
        let mode = perms.mode();
        perms.set_mode(mode | 0o200);
    }
    #[cfg(windows)]
    {
        perms.set_readonly(false);
    }
    let _ = fs::set_permissions(path, perms);
}

fn clear_readonly_recursive(dir: &Path) {
    clear_readonly(dir);
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            clear_readonly_recursive(&p);
        } else {
            clear_readonly(&p);
        }
    }
}

pub fn cmd_mkdir(args: &[String]) -> ExitCode {
    let mut parents = false;
    let mut verbose = false;
    let mut targets = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-p" | "--parents" => parents = true,
            "-v" | "--verbose" => verbose = true,
            "-pv" | "-vp" => {
                parents = true;
                verbose = true;
            }
            "--help" => {
                println!("Usage: mkdir [-pv] <dir...>");
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') => {
                eprintln!("mkdir: invalid option '{s}'");
                return ExitCode::from(2);
            }
            _ => targets.push(arg.as_str()),
        }
    }

    if targets.is_empty() {
        eprintln!("mkdir: missing operand");
        return ExitCode::from(1);
    }

    let mut had_error = false;
    for raw in targets {
        let res = if parents {
            fs::create_dir_all(raw)
        } else {
            fs::create_dir(raw)
        };
        match res {
            Ok(()) if verbose => println!("mkdir: created directory '{raw}'"),
            Ok(()) => {}
            Err(err) => {
                eprintln!("mkdir: cannot create directory '{raw}': {err}");
                had_error = true;
            }
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

pub fn cmd_touch(args: &[String]) -> ExitCode {
    let targets: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|s| !s.starts_with('-'))
        .collect();
    if targets.is_empty() {
        eprintln!("touch: missing file operand");
        return ExitCode::from(1);
    }

    let mut had_error = false;
    let now = SystemTime::now();
    for raw in targets {
        let path = Path::new(raw);
        let res = if path.exists() {
            OpenOptions::new()
                .write(true)
                .open(path)
                .and_then(|file| file.set_modified(now))
        } else {
            OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(path)
                .map(|_| ())
        };
        if let Err(err) = res {
            eprintln!("touch: cannot touch '{raw}': {err}");
            had_error = true;
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

pub fn cmd_cp(args: &[String]) -> ExitCode {
    let mut recursive = false;
    let mut verbose = false;
    let mut positional = Vec::new();

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for ch in arg[1..].chars() {
                match ch {
                    'r' | 'R' | 'a' => recursive = true,
                    'v' => verbose = true,
                    'f' | 'p' => {}
                    _ => {
                        eprintln!("cp: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
        } else {
            positional.push(PathBuf::from(arg));
        }
    }

    if positional.len() < 2 {
        eprintln!("Usage: cp [-rfv] <source...> <dest>");
        return ExitCode::from(2);
    }

    let dest = positional.pop().expect("len >= 2");
    let dest_is_dir = dest.is_dir();
    if positional.len() > 1 && !dest_is_dir {
        eprintln!("cp: target '{}' is not a directory", dest.display());
        return ExitCode::from(1);
    }

    let mut had_error = false;
    for src in &positional {
        let target = if dest_is_dir {
            match src.file_name() {
                Some(name) => dest.join(name),
                None => dest.clone(),
            }
        } else {
            dest.clone()
        };
        if let Err(err) = copy_entry(src, &target, recursive, verbose) {
            eprintln!("cp: cannot copy '{}': {err}", src.display());
            had_error = true;
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn copy_entry(src: &Path, dst: &Path, recursive: bool, verbose: bool) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    if meta.is_dir() {
        if !recursive {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                "omitting directory (use -r)",
            ));
        }
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_entry(&entry.path(), &dst.join(entry.file_name()), true, verbose)?;
        }
    } else {
        fs::copy(src, dst)?;
        if verbose {
            println!("'{}' -> '{}'", src.display(), dst.display());
        }
    }
    Ok(())
}

pub fn cmd_mv(args: &[String]) -> ExitCode {
    let mut verbose = false;
    let mut positional = Vec::new();
    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for ch in arg[1..].chars() {
                match ch {
                    'v' => verbose = true,
                    'f' | 'n' | 'i' => {}
                    _ => {
                        eprintln!("mv: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
        } else {
            positional.push(PathBuf::from(arg));
        }
    }

    if positional.len() < 2 {
        eprintln!("Usage: mv [-fv] <source...> <dest>");
        return ExitCode::from(2);
    }

    let dest = positional.pop().expect("len >= 2");
    let dest_is_dir = dest.is_dir();
    if positional.len() > 1 && !dest_is_dir {
        eprintln!("mv: target '{}' is not a directory", dest.display());
        return ExitCode::from(1);
    }

    let mut had_error = false;
    for src in &positional {
        let target = if dest_is_dir {
            match src.file_name() {
                Some(name) => dest.join(name),
                None => dest.clone(),
            }
        } else {
            dest.clone()
        };
        let res = fs::rename(src, &target).or_else(|_| {
            // Fallback khi chuyển khác ổ đĩa / phân vùng (EXDEV).
            copy_entry(src, &target, true, false)?;
            if src.is_dir() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            }
        });
        match res {
            Ok(()) if verbose => println!("renamed '{}' -> '{}'", src.display(), target.display()),
            Ok(()) => {}
            Err(err) => {
                eprintln!("mv: cannot move '{}': {err}", src.display());
                had_error = true;
            }
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn display_clean_path(path: &Path) -> String {
    let s = path.display().to_string();
    // Gỡ tiền tố UNC `\\?\` trên Windows khi canonicalize để in ra đường dẫn dễ đọc.
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_root_paths_in_rm() {
        assert!(is_dangerous_root(Path::new("/")));
        assert!(is_dangerous_root(Path::new(".")));
        assert!(is_dangerous_root(Path::new("..")));
        assert!(is_dangerous_root(Path::new("C:\\")));
        assert!(is_dangerous_root(Path::new("C:/")));
        assert!(!is_dangerous_root(Path::new("C:\\temp\\foo")));
        assert!(!is_dangerous_root(Path::new("node_modules")));
    }
}
