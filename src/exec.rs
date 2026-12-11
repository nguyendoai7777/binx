use std::process::{Command, ExitCode};

#[cfg(unix)]
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::process::CommandExt;

#[cfg(all(unix, not(target_os = "macos")))]
use std::process::Stdio;

#[cfg(windows)]
use std::env;
#[cfg(windows)]
use std::path::{Path, PathBuf};

/// Thực thi chương trình đích và trả về mã thoát tương ứng.
/// Trên Unix thay thế trực tiếp tiến trình hiện tại (`exec`) để không tốn process phụ.
#[cfg(unix)]
pub fn run_command(program: &str, args: &[String]) -> ExitCode {
    let err = Command::new(program).args(args).exec();
    eprintln!("binx: failed to run '{program}': {err}");
    ExitCode::from(127)
}

#[cfg(windows)]
pub fn run_command(program: &str, args: &[String]) -> ExitCode {
    let resolved = resolve_program_windows(program);
    let mut cmd = match resolved {
        Some(path) => Command::new(path),
        None => Command::new(program),
    };
    match cmd.args(args).status() {
        Ok(status) => exit_code_from_status(status.code()),
        Err(err) => {
            eprintln!("binx: failed to run '{program}': {err}");
            ExitCode::from(127)
        }
    }
}

/// Mở trình quản lý tệp (Explorer / Finder / xdg-open) cho các đường dẫn truyền vào.
#[cfg(target_os = "macos")]
pub fn open_paths(args: &[String]) -> ExitCode {
    let targets: Vec<String> = if args.is_empty() {
        vec![".".to_string()]
    } else {
        args.to_vec()
    };
    // Gọi đường dẫn tuyệt đối để tránh gọi đệ quy vào chính lệnh `open` của bin-pacher.
    run_command("/usr/bin/open", &targets)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn open_paths(args: &[String]) -> ExitCode {
    let targets: Vec<&str> = if args.is_empty() {
        vec!["."]
    } else {
        args.iter().map(String::as_str).collect()
    };
    for target in targets {
        let res = Command::new("xdg-open")
            .arg(target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Err(err) = res {
            eprintln!("binx: failed to launch xdg-open for '{target}': {err}");
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}

#[cfg(windows)]
pub fn open_paths(args: &[String]) -> ExitCode {
    let targets: Vec<&str> = if args.is_empty() {
        vec!["."]
    } else {
        args.iter().map(String::as_str).collect()
    };
    for target in targets {
        // explorer.exe thường trả mã thoát 1 kể cả khi mở thành công nên chỉ cần spawn.
        if let Err(err) = Command::new("explorer.exe").arg(target).spawn() {
            eprintln!("binx: failed to launch explorer.exe for '{target}': {err}");
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}

/// Xoá màn hình terminal.
#[cfg(unix)]
pub fn clear_screen() -> ExitCode {
    let err = Command::new("clear").exec();
    // Fallback bằng mã ANSI nếu hệ thống không có lệnh `clear`.
    let _ = err;
    let mut stdout = io::stdout();
    let _ = stdout.write_all(b"\x1b[2J\x1b[3J\x1b[H");
    let _ = stdout.flush();
    ExitCode::SUCCESS
}

#[cfg(windows)]
pub fn clear_screen() -> ExitCode {
    match Command::new("cmd").args(["/C", "cls"]).status() {
        Ok(status) => exit_code_from_status(status.code()),
        Err(err) => {
            eprintln!("binx: failed to clear screen: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
fn exit_code_from_status(code: Option<i32>) -> ExitCode {
    match code {
        Some(0) => ExitCode::SUCCESS,
        Some(c) => ExitCode::from((c & 0xff) as u8),
        None => ExitCode::from(1),
    }
}

/// Tìm tệp thực thi trong PATH theo PATHEXT (hỗ trợ cả `.exe`, `.cmd`, `.bat` như npm/pnpm).
#[cfg(windows)]
fn resolve_program_windows(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 || path.extension().is_some() {
        return Some(path.to_path_buf());
    }
    let path_var = env::var_os("PATH")?;
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    let exts: Vec<String> = pathext
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();

    for dir in env::split_paths(&path_var) {
        for ext in &exts {
            let candidate = dir.join(format!("{program}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
