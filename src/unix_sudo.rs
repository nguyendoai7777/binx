use std::process::ExitCode;

#[cfg(windows)]
use std::env;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::io::{self, Write};
#[cfg(windows)]
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
#[cfg(windows)]
use std::time::{SystemTime, UNIX_EPOCH};

use crate::exec;

#[cfg(windows)]
use crate::unix_tools;

#[cfg(any(windows, test))]
const INTERACTIVE_COMMANDS: &[&str] = &[
    "nano",
    "vim",
    "nvim",
    "vi",
    "less",
    "more",
    "pwsh",
    "powershell",
    "cmd",
    "lazygit",
    "lg",
    "diskpart",
];

pub fn cmd_sudo(args: &[String]) -> ExitCode {
    if args.first().map(String::as_str) == Some("--help")
        || args.first().map(String::as_str) == Some("-h")
    {
        print_sudo_help();
        return ExitCode::SUCCESS;
    }

    #[cfg(not(windows))]
    {
        // Trên Unix chỉ chạy khi gọi thủ công `bin-pacher run sudo ...`.
        exec::run_command("/usr/bin/sudo", args)
    }

    #[cfg(windows)]
    {
        run_sudo_windows(args)
    }
}

fn print_sudo_help() {
    println!(
        "Usage: sudo [-i | -s | -n | --new-window] [command [args...]]\n\n\
         Runs a command with Administrator privileges on Windows.\n\
         - No command / -i / -s : open an elevated shell in the current directory\n\
         - -n, --new-window     : run command in a separate elevated window\n\
         Uses gsudo or Windows 11 native sudo if available, otherwise built-in UAC elevation."
    );
}

#[cfg(any(windows, test))]
fn is_interactive_command(program: &str) -> bool {
    let base = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    let stem = base.strip_suffix(".exe").unwrap_or(&base);
    INTERACTIVE_COMMANDS.contains(&stem)
}

#[cfg(windows)]
fn run_sudo_windows(args: &[String]) -> ExitCode {
    let mut new_window = false;
    let mut open_shell = false;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-i" | "-s" => {
                open_shell = true;
                idx += 1;
            }
            "-n" | "--new-window" => {
                new_window = true;
                idx += 1;
            }
            "--" => {
                idx += 1;
                break;
            }
            _ => break,
        }
    }

    let cmd_args = &args[idx..];
    if cmd_args.is_empty() {
        open_shell = true;
    }

    if open_shell && cmd_args.is_empty() {
        let shell = detect_windows_shell();
        if is_windows_admin() {
            return exec::run_command(shell, &[]);
        }
        return run_elevated_new_window(shell, &[]);
    }

    let program = &cmd_args[0];
    let rest = &cmd_args[1..];

    // 1. Nếu terminal hiện tại đã có quyền Admin thì chạy trực tiếp, không bật UAC thừa.
    if is_windows_admin() {
        return exec::run_command(program, rest);
    }

    // 2. Nếu có gsudo (inline console thật) thì ủy quyền thẳng.
    if !new_window
        && let Some(gsudo) = find_external_tool("gsudo")
    {
        return exec::run_command(&gsudo.to_string_lossy(), cmd_args);
    }

    // 3. Nếu Windows 11 native sudo đã bật thì ủy quyền thẳng.
    if !new_window && is_windows_native_sudo_enabled() {
        return exec::run_command(r"C:\Windows\System32\sudo.exe", cmd_args);
    }

    // 4. Built-in UAC elevation qua Start-Process -Verb RunAs.
    if new_window || is_interactive_command(program) {
        run_elevated_new_window(program, rest)
    } else {
        run_elevated_inline(program, rest)
    }
}

#[cfg(windows)]
fn detect_windows_shell() -> &'static str {
    if Command::new("pwsh").arg("-Version").output().is_ok() {
        "pwsh"
    } else {
        "powershell"
    }
}

#[cfg(windows)]
fn is_windows_admin() -> bool {
    let shell = detect_windows_shell();
    let script = "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)";
    Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .is_ok_and(|o| {
            o.status.success() && String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("true")
        })
}

#[cfg(windows)]
fn find_external_tool(name: &str) -> Option<PathBuf> {
    let self_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    for candidate in unix_tools::find_in_path(name, true) {
        if let (Some(cd), Some(sd)) = (candidate.parent(), self_dir.as_deref()) {
            let same = match (cd.canonicalize(), sd.canonicalize()) {
                (Ok(a), Ok(b)) => a == b,
                _ => cd == sd,
            };
            if same {
                continue;
            }
        }
        return Some(candidate);
    }
    None
}

#[cfg(windows)]
fn is_windows_native_sudo_enabled() -> bool {
    let native = Path::new(r"C:\Windows\System32\sudo.exe");
    if !native.is_file() {
        return false;
    }
    let out = Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Sudo",
            "/v",
            "Enabled",
        ])
        .output();
    let Ok(out) = out else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // 0x0 = Disabled; 0x1 = ForceNewWindow, 0x2 = DisableInput, 0x3 = Normal (Inline).
    !text.contains("0x0")
}

#[cfg(windows)]
fn run_elevated_new_window(program: &str, args: &[String]) -> ExitCode {
    let shell = detect_windows_shell();
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let quoted_args = join_windows_args(args);
    let ps_script = r#"
$prog = $env:BP_SUDO_PROG
$argStr = $env:BP_SUDO_ARGS
$cwd = $env:BP_SUDO_CWD
try {
    if ([string]::IsNullOrEmpty($argStr)) {
        $p = Start-Process -FilePath $prog -WorkingDirectory $cwd -Verb RunAs -Wait -PassThru
    } else {
        $p = Start-Process -FilePath $prog -ArgumentList $argStr -WorkingDirectory $cwd -Verb RunAs -Wait -PassThru
    }
    exit $p.ExitCode
} catch {
    [Console]::Error.WriteLine("sudo: $($_.Exception.Message)")
    exit 1
}
"#;
    let status = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_script])
        .env("BP_SUDO_PROG", program)
        .env("BP_SUDO_ARGS", quoted_args)
        .env("BP_SUDO_CWD", cwd)
        .status();
    match status {
        Ok(s) => match s.code() {
            Some(0) => ExitCode::SUCCESS,
            Some(c) => ExitCode::from((c & 0xff) as u8),
            None => ExitCode::from(1),
        },
        Err(err) => {
            eprintln!("sudo: failed to elevate: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
fn run_elevated_inline(program: &str, args: &[String]) -> ExitCode {
    let shell = detect_windows_shell();
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = env::temp_dir();
    let out_file = tmp_dir.join(format!("bp-sudo-{stamp}.out"));
    let err_file = tmp_dir.join(format!("bp-sudo-{stamp}.err"));
    let code_file = tmp_dir.join(format!("bp-sudo-{stamp}.code"));

    // Dùng cmd /C trong tiến trình elevated để hỗ trợ cả .exe, .cmd, .bat và lệnh nội bộ cmd,
    // chuyển stdout/stderr về tệp tạm rồi in lại ngay trong terminal gốc.
    let mut cmd_line = String::from("/C ");
    cmd_line.push_str(&quote_cmd_arg(program));
    for a in args {
        cmd_line.push(' ');
        cmd_line.push_str(&quote_cmd_arg(a));
    }
    cmd_line.push_str(&format!(
        " 1>{} 2>{} & echo %ERRORLEVEL%>{}",
        quote_cmd_arg(&out_file.to_string_lossy()),
        quote_cmd_arg(&err_file.to_string_lossy()),
        quote_cmd_arg(&code_file.to_string_lossy()),
    ));

    let ps_script = r#"
try {
    $p = Start-Process -FilePath 'cmd.exe' -ArgumentList $env:BP_SUDO_CMD -WorkingDirectory $env:BP_SUDO_CWD -Verb RunAs -WindowStyle Hidden -Wait -PassThru
    exit $p.ExitCode
} catch {
    [Console]::Error.WriteLine("sudo: $($_.Exception.Message)")
    exit 126
}
"#;
    let status = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_script])
        .env("BP_SUDO_CMD", cmd_line)
        .env("BP_SUDO_CWD", cwd)
        .status();

    if let Ok(bytes) = fs::read(&out_file) {
        let _ = io::stdout().write_all(&bytes);
    }
    if let Ok(bytes) = fs::read(&err_file) {
        let _ = io::stderr().write_all(&bytes);
    }
    let exit_code = fs::read_to_string(&code_file)
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .or_else(|| status.ok().and_then(|s| s.code()))
        .unwrap_or(1);

    let _ = fs::remove_file(&out_file);
    let _ = fs::remove_file(&err_file);
    let _ = fs::remove_file(&code_file);

    if exit_code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from((exit_code & 0xff) as u8)
    }
}

#[cfg(windows)]
fn join_windows_args(args: &[String]) -> String {
    args.iter()
        .map(|a| quote_cmd_arg(a))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(any(windows, test))]
fn quote_cmd_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| matches!(c, ' ' | '\t' | '"')) {
        return arg.to_string();
    }
    let escaped = arg.replace('"', "\\\"");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_interactive_commands() {
        assert!(is_interactive_command("nano"));
        assert!(is_interactive_command("C:\\Program Files\\PowerShell\\7\\pwsh.exe"));
        assert!(!is_interactive_command("winget"));
        assert!(!is_interactive_command("rm"));
    }

    #[test]
    fn quotes_windows_args_with_spaces() {
        assert_eq!(quote_cmd_arg("hello"), "hello");
        assert_eq!(quote_cmd_arg("Program Files"), "\"Program Files\"");
    }
}
