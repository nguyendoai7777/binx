mod commands;
mod completions;
mod completions_data;
mod exec;
mod fuzzy;
mod install;
mod path_env;
mod tui;
mod unix_disk;
mod unix_disk_vol;
mod unix_fs;
mod unix_grep;
mod unix_ipcfg;
mod unix_ipcfg_sys;
mod unix_ls;
mod unix_pfind;
mod unix_pkill;
mod unix_proc;
mod unix_proc_name;
mod unix_sudo;
mod unix_sys_usage;
mod unix_text;
mod unix_tools;

use std::env;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;

use crate::commands::{COMMANDS, CommandScope, dispatch, find_command};
use crate::install::{InstallOptions, MAIN_BIN_NAME};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let invoked = args
        .first()
        .and_then(|arg0| extract_invoked_name(arg0))
        .unwrap_or_default();

    // Multi-call dispatch: nếu binary được gọi qua tên lệnh (symlink / hardlink) thì chạy thẳng.
    if let Some(spec) = find_command(&invoked) {
        return dispatch(spec, &args[1..]);
    }

    run_cli(&invoked, &args[1..])
}

fn is_installer_binary_name(invoked: &str) -> bool {
    invoked.starts_with("binx_") || invoked.starts_with("binx-")
}

fn extract_invoked_name(arg0: &str) -> Option<String> {
    let file_name = arg0.rsplit(['/', '\\']).next()?;
    if file_name.is_empty() {
        return None;
    }
    let lower = file_name.to_ascii_lowercase();
    let stripped = lower.strip_suffix(".exe").unwrap_or(&lower);
    Some(stripped.to_string())
}

fn run_cli(invoked: &str, args: &[String]) -> ExitCode {
    let Some(subcmd) = args.first().map(String::as_str) else {
        if is_installer_binary_name(invoked) {
            let code = install::run_install(&InstallOptions::default());
            if !io::stdout().is_terminal() {
                notify_install_result(code == ExitCode::SUCCESS);
            }
            return code;
        }
        if io::stdout().is_terminal() {
            return tui::run_tui();
        }
        print_help();
        return ExitCode::SUCCESS;
    };

    let rest = &args[1..];
    match subcmd {
        "tui" => tui::run_tui(),
        "install" => handle_install(rest),
        "uninstall" => handle_uninstall(rest),
        "status" | "doctor" => handle_status(rest),
        "list" => {
            print_command_list();
            ExitCode::SUCCESS
        }
        "run" => handle_run(rest),
        "__complete" => completions::cmd_complete(rest),
        "hook" => completions::cmd_hook(rest),
        "version" | "-V" | "--version" => {
            println!("{MAIN_BIN_NAME} {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "help" | "-h" | "--help" => {
            print_help();
            ExitCode::SUCCESS
        }
        other => {
            if let Some(spec) = find_command(other) {
                return dispatch(spec, rest);
            }
            eprintln!("{MAIN_BIN_NAME}: unknown subcommand '{other}'. Run '{MAIN_BIN_NAME} --help'.");
            ExitCode::from(2)
        }
    }
}

fn handle_install(args: &[String]) -> ExitCode {
    let mut opts = InstallOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("{MAIN_BIN_NAME}: --dir requires a path argument");
                    return ExitCode::from(2);
                };
                opts.dir = Some(PathBuf::from(val));
                i += 2;
            }
            "--no-path" => {
                opts.update_path = false;
                i += 1;
            }
            "--no-profile" => {
                opts.update_pwsh_profile = false;
                i += 1;
            }
            "--force" | "-f" => {
                opts.force = true;
                i += 1;
            }
            "-h" | "--help" => {
                println!(
                    "Usage: {MAIN_BIN_NAME} install [--dir <path>] [--no-path] [--no-profile] [--force]\n\n\
                     Installs {MAIN_BIN_NAME}, links commands into the bin directory, configures PATH,\n\
                     and (on Windows) unaliases conflicting PowerShell built-ins."
                );
                return ExitCode::SUCCESS;
            }
            unknown => {
                eprintln!("{MAIN_BIN_NAME}: unknown option for install: '{unknown}'");
                return ExitCode::from(2);
            }
        }
    }
    install::run_install(&opts)
}

fn handle_uninstall(args: &[String]) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut update_path = true;
    let mut update_profile = true;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("{MAIN_BIN_NAME}: --dir requires a path argument");
                    return ExitCode::from(2);
                };
                dir = Some(PathBuf::from(val));
                i += 2;
            }
            "--no-path" => {
                update_path = false;
                i += 1;
            }
            "--no-profile" => {
                update_profile = false;
                i += 1;
            }
            "-h" | "--help" => {
                println!(
                    "Usage: {MAIN_BIN_NAME} uninstall [--dir <path>] [--no-path] [--no-profile]\n\n\
                     Removes managed command links, {MAIN_BIN_NAME}, and PATH/profile entries."
                );
                return ExitCode::SUCCESS;
            }
            unknown => {
                eprintln!("{MAIN_BIN_NAME}: unknown option for uninstall: '{unknown}'");
                return ExitCode::from(2);
            }
        }
    }
    install::run_uninstall(dir.as_deref(), update_path, update_profile)
}

fn handle_status(args: &[String]) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("{MAIN_BIN_NAME}: --dir requires a path argument");
                    return ExitCode::from(2);
                };
                dir = Some(PathBuf::from(val));
                i += 2;
            }
            unknown => {
                eprintln!("{MAIN_BIN_NAME}: unknown option for status: '{unknown}'");
                return ExitCode::from(2);
            }
        }
    }
    install::run_status(dir.as_deref())
}

fn handle_run(args: &[String]) -> ExitCode {
    let Some(cmd_name) = args.first() else {
        eprintln!("Usage: {MAIN_BIN_NAME} run <command> [args...]");
        return ExitCode::from(2);
    };
    let Some(spec) = find_command(cmd_name) else {
        eprintln!("{MAIN_BIN_NAME}: unknown command '{cmd_name}'. Run '{MAIN_BIN_NAME} list'.");
        return ExitCode::from(2);
    };
    dispatch(spec, &args[1..])
}

fn print_command_list() {
    let mut current_group = "";
    for spec in COMMANDS {
        if spec.group != current_group {
            if !current_group.is_empty() {
                println!();
            }
            let suffix = if spec.scope == CommandScope::WindowsOnly && !cfg!(windows) {
                " (installed on Windows)"
            } else {
                ""
            };
            println!("[{}]{suffix}", spec.group);
            current_group = spec.group;
        }
        let note = if !spec.scope.enabled_on_current_os() && spec.scope != CommandScope::WindowsOnly {
            " [OS built-in]"
        } else {
            ""
        };
        println!("  {:<8} {}{note}", spec.name, spec.summary);
    }
}

fn notify_install_result(success: bool) {
    let title = "binx";
    let body = if success {
        "Installed success"
    } else {
        "Install failed"
    };

    #[cfg(target_os = "linux")]
    {
        let urgency = if success { "normal" } else { "critical" };
        let sent = std::process::Command::new("notify-send")
            .args(["-a", "binx", "-u", urgency, title, body])
            .status()
            .is_ok_and(|s| s.success());
        if !sent {
            let flag = if success { "--info" } else { "--error" };
            let _ = std::process::Command::new("zenity")
                .args([flag, "--title", title, "--text", body])
                .status();
        }
    }

    #[cfg(target_os = "macos")]
    {
        let script = format!("display notification \"{body}\" with title \"{title}\"");
        let _ = std::process::Command::new("osascript")
            .args(["-e", &script])
            .status();
    }

    #[cfg(windows)]
    {
        let _ = (title, body);
    }
}

fn print_help() {
    let default_dir = path_env::default_bin_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "~/.local/bin".to_string());
    println!(
        "{MAIN_BIN_NAME} {} — single multi-call binary replacing shell aliases\n\n\
         USAGE:\n  \
           {MAIN_BIN_NAME} install [--dir <path>] [--no-path] [--no-profile] [--force]\n  \
           {MAIN_BIN_NAME} uninstall [--dir <path>] [--no-path] [--no-profile]\n  \
           {MAIN_BIN_NAME} status [--dir <path>]\n  \
           {MAIN_BIN_NAME} list\n  \
           {MAIN_BIN_NAME} run <command> [args...]\n  \
           {MAIN_BIN_NAME} hook <zsh|bash|fish|powershell>\n\n\
         DEFAULT INSTALL DIR:\n  \
           {default_dir}\n\n\
         Run '{MAIN_BIN_NAME} list' to inspect all {} built-in commands.",
        env!("CARGO_PKG_VERSION"),
        COMMANDS.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_unix_and_windows_invoked_names() {
        assert_eq!(extract_invoked_name("/home/u/.local/bin/gst").as_deref(), Some("gst"));
        assert_eq!(extract_invoked_name("ii").as_deref(), Some("ii"));
        assert_eq!(extract_invoked_name("C:\\Users\\u\\bin\\OPEN.EXE").as_deref(), Some("open"));
        assert_eq!(extract_invoked_name("binx.exe").as_deref(), Some("binx"));
    }

    #[test]
    fn detects_release_installer_binary_names() {
        assert!(is_installer_binary_name("binx_0.1.0_linux_amd64"));
        assert!(is_installer_binary_name("binx_0.1.0_win_x64"));
        assert!(is_installer_binary_name("binx_0.1.0_macos_arm64"));
        assert!(!is_installer_binary_name("binx"));
    }
}
