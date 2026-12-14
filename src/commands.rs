use std::process::ExitCode;

use crate::{
    exec, unix_disk, unix_fs, unix_grep, unix_ipcfg, unix_ls, unix_pfind, unix_pkill, unix_sudo,
    unix_text, unix_tools,
};

const COLOR_BLUE: &str = "\x1b[34m";
const COLOR_GREEN: &str = "\x1b[32m";
const COLOR_RESET: &str = "\x1b[0m";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandScope {
    /// Cài trên cả Windows, macOS, Linux.
    All,
    /// Chỉ link khi `install` trên Windows (Linux/macOS giữ nguyên coreutils / built-in hệ thống).
    WindowsOnly,
    /// Chỉ link khi `install` trên Linux / macOS (Windows giữ nguyên built-in như `ii`, `cls`).
    UnixOnly,
    /// Link trên Windows / Linux (macOS giữ nguyên `/usr/bin/open` hệ thống).
    NotMacOs,
}

impl CommandScope {
    pub const fn enabled_on_current_os(self) -> bool {
        match self {
            Self::All => true,
            Self::WindowsOnly => cfg!(windows),
            Self::UnixOnly => cfg!(unix),
            Self::NotMacOs => !cfg!(target_os = "macos"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CommandAction {
    OpenPath,
    ClearScreen,
    /// Chạy `<program> <fixed_args...> <user_args...>`
    Forward {
        program: &'static str,
        fixed_args: &'static [&'static str],
    },
    /// Giống `ba`/`pa`/`na`: nếu tham số đầu là `-D` thì in xanh dương và chạy `<program> add -D ...`,
    /// ngược lại in xanh lá và chạy `<program> add ...`.
    PkgAdd {
        program: &'static str,
    },
    /// `git reset --hard origin/<branch> [rest...]`
    GitResetHardOrigin,
    /// Lệnh cài đặt sẵn bằng Rust thuần (Unix coreutils cho Windows).
    Builtin(fn(&[String]) -> ExitCode),
}

#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    pub name: &'static str,
    pub group: &'static str,
    pub summary: &'static str,
    pub scope: CommandScope,
    pub action: CommandAction,
}

const fn forward(
    name: &'static str,
    group: &'static str,
    summary: &'static str,
    program: &'static str,
    fixed_args: &'static [&'static str],
) -> CommandSpec {
    CommandSpec {
        name,
        group,
        summary,
        scope: CommandScope::All,
        action: CommandAction::Forward {
            program,
            fixed_args,
        },
    }
}

const fn win_unix(
    name: &'static str,
    summary: &'static str,
    func: fn(&[String]) -> ExitCode,
) -> CommandSpec {
    CommandSpec {
        name,
        group: "unix",
        summary,
        scope: CommandScope::WindowsOnly,
        action: CommandAction::Builtin(func),
    }
}

fn cmd_ls_default(args: &[String]) -> ExitCode {
    unix_ls::cmd_ls(args, false)
}

fn cmd_ll_default(args: &[String]) -> ExitCode {
    unix_ls::cmd_ls(args, true)
}

fn cmd_clear_builtin(_args: &[String]) -> ExitCode {
    exec::clear_screen()
}

pub const COMMANDS: &[CommandSpec] = &[
    // System
    CommandSpec {
        name: "ii",
        group: "system",
        summary: "Mở Explorer / Finder / trình quản lý tệp tại thư mục (mặc định .)",
        scope: CommandScope::UnixOnly,
        action: CommandAction::OpenPath,
    },
    CommandSpec {
        name: "open",
        group: "system",
        summary: "Đồng nhất lệnh mở thư mục / tệp trên Windows, macOS, Linux",
        scope: CommandScope::NotMacOs,
        action: CommandAction::OpenPath,
    },
    CommandSpec {
        name: "cls",
        group: "system",
        summary: "Xoá màn hình terminal",
        scope: CommandScope::UnixOnly,
        action: CommandAction::ClearScreen,
    },
    CommandSpec {
        name: "disk",
        group: "system",
        summary: "Xem dung lượng ổ đĩa (-a) và kiểm tra dung lượng thư mục / tệp (-c [path])",
        scope: CommandScope::All,
        action: CommandAction::Builtin(unix_disk::cmd_disk),
    },
    CommandSpec {
        name: "pfind",
        group: "system",
        summary: "Tìm tiến trình (fuzzy) kèm PID | CPU | RAM | GPU | Port",
        scope: CommandScope::All,
        action: CommandAction::Builtin(unix_pfind::cmd_pfind),
    },
    CommandSpec {
        name: "pkill",
        group: "system",
        summary: "Kill tiến trình + toàn bộ tiến trình con (<pid>) hoặc theo port (-p <port>)",
        scope: CommandScope::All,
        action: CommandAction::Builtin(unix_pkill::cmd_kill),
    },
    CommandSpec {
        name: "ipcfg",
        group: "system",
        summary: "Xem thông tin mạng gọn (IPv4, Subnet, Gateway, DNS, IPv6; -a hiện tất cả)",
        scope: CommandScope::All,
        action: CommandAction::Builtin(unix_ipcfg::cmd_ipcfg),
    },
    // Bun
    forward("bi", "bun", "bun install", "bun", &["install"]),
    CommandSpec {
        name: "ba",
        group: "bun",
        summary: "bun add [-D] <pkg...>",
        scope: CommandScope::All,
        action: CommandAction::PkgAdd { program: "bun" },
    },
    forward("bd", "bun", "bun remove <pkg...>", "bun", &["remove"]),
    forward("br", "bun", "bun run <script> [args...]", "bun", &["run"]),
    forward("bs", "bun", "bun start", "bun", &["start"]),
    // Pnpm
    forward("pi", "pnpm", "pnpm install", "pnpm", &["install"]),
    CommandSpec {
        name: "pa",
        group: "pnpm",
        summary: "pnpm add [-D] <pkg...>",
        scope: CommandScope::All,
        action: CommandAction::PkgAdd { program: "pnpm" },
    },
    forward("pr", "pnpm", "pnpm remove <pkg...>", "pnpm", &["remove"]),
    // Npm
    forward("ns", "npm", "npm start", "npm", &["start"]),
    forward("nb", "npm", "npm run build", "npm", &["run", "build"]),
    forward("nr", "npm", "npm run <script> [args...]", "npm", &["run"]),
    CommandSpec {
        name: "na",
        group: "npm",
        summary: "npm add [-D] <pkg...>",
        scope: CommandScope::All,
        action: CommandAction::PkgAdd { program: "npm" },
    },
    // Git
    forward("gst", "git", "git status", "git", &["status"]),
    forward("gcl", "git", "git clone <repo> [dir]", "git", &["clone"]),
    forward("grhc", "git", "git reset --hard <ref>", "git", &["reset", "--hard"]),
    forward("gcmm", "git", "git commit -m <message>", "git", &["commit", "-m"]),
    forward("grc", "git", "git reset <ref>", "git", &["reset"]),
    CommandSpec {
        name: "grho",
        group: "git",
        summary: "git reset --hard origin/<branch>",
        scope: CommandScope::All,
        action: CommandAction::GitResetHardOrigin,
    },
    forward("gmg", "git", "git merge <branch>", "git", &["merge"]),
    forward("lg", "git", "lazygit", "lazygit", &[]),
    forward("gnb", "git", "git checkout -b <branch>", "git", &["checkout", "-b"]),
    forward("gpl", "git", "git pull", "git", &["pull"]),
    forward("gph", "git", "git push", "git", &["push"]),
    forward("gfph", "git", "git push -f", "git", &["push", "-f"]),
    // Unix commands for Windows (pwsh / pwsh7 / cmd)
    win_unix("pwd", "In thư mục hiện tại (hỗ trợ -P)", unix_fs::cmd_pwd),
    win_unix("rm", "Xoá tệp / thư mục (hỗ trợ -r, -f, -rf, -v, -d)", unix_fs::cmd_rm),
    win_unix("cat", "In nội dung tệp / stdin (hỗ trợ -n, -b, -E)", unix_text::cmd_cat),
    win_unix("grep", "Tìm kiếm văn bản (hỗ trợ -i, -n, -r, -v, -c, -l, -F, -w, ^/$/|)", unix_grep::cmd_grep),
    win_unix("nano", "Mở GNU nano (tự tìm trong Git/MSYS2/PATH, hoặc --notepad)", unix_tools::cmd_nano),
    win_unix("touch", "Tạo tệp rỗng hoặc cập nhật thời gian sửa đổi", unix_fs::cmd_touch),
    win_unix("which", "Tìm đường dẫn thực thi trong PATH (hỗ trợ -a)", unix_tools::cmd_which),
    win_unix("head", "In N dòng đầu (mặc định 10, hỗ trợ -n <N>)", unix_text::cmd_head),
    win_unix("tail", "In N dòng cuối (hỗ trợ -n <N>, -f)", unix_text::cmd_tail),
    win_unix("wc", "Đếm dòng, từ, byte (hỗ trợ -l, -w, -c)", unix_text::cmd_wc),
    win_unix("ls", "Liệt kê thư mục (hỗ trợ -a, -l, -h, -1)", cmd_ls_default),
    win_unix("ll", "Liệt kê thư mục chi tiết (ls -lah)", cmd_ll_default),
    win_unix("mkdir", "Tạo thư mục (hỗ trợ -p, -v)", unix_fs::cmd_mkdir),
    win_unix("cp", "Chép tệp / thư mục (hỗ trợ -r, -f, -v)", unix_fs::cmd_cp),
    win_unix("mv", "Di chuyển / đổi tên tệp / thư mục (hỗ trợ -f, -v)", unix_fs::cmd_mv),
    win_unix("sudo", "Chạy lệnh với quyền Administrator (UAC / gsudo / Win11 sudo)", unix_sudo::cmd_sudo),
    win_unix("clear", "Xoá màn hình terminal", cmd_clear_builtin),
];

pub fn find_command(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|cmd| cmd.name == name)
}

pub fn dispatch(spec: &CommandSpec, args: &[String]) -> ExitCode {
    match spec.action {
        CommandAction::OpenPath => exec::open_paths(args),
        CommandAction::ClearScreen => exec::clear_screen(),
        CommandAction::Forward {
            program,
            fixed_args,
        } => {
            let full_args = build_forward_args(fixed_args, args);
            exec::run_command(program, &full_args)
        }
        CommandAction::PkgAdd { program } => dispatch_pkg_add(program, args),
        CommandAction::GitResetHardOrigin => dispatch_git_reset_hard_origin(args),
        CommandAction::Builtin(func) => func(args),
    }
}

fn build_forward_args(fixed_args: &[&str], user_args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(fixed_args.len() + user_args.len());
    out.extend(fixed_args.iter().map(|s| (*s).to_string()));
    out.extend(user_args.iter().cloned());
    out
}

fn dispatch_pkg_add(program: &str, args: &[String]) -> ExitCode {
    let (is_dev, rest) = match args.first().map(String::as_str) {
        Some("-D") | Some("--dev") => (true, &args[1..]),
        _ => (false, args),
    };

    if is_dev {
        println!("{COLOR_BLUE}Install to devDependencies{COLOR_RESET}");
        let mut full = Vec::with_capacity(rest.len() + 2);
        full.push("add".to_string());
        full.push("-D".to_string());
        full.extend(rest.iter().cloned());
        exec::run_command(program, &full)
    } else {
        println!("{COLOR_GREEN}Install to dependencies{COLOR_RESET}");
        let mut full = Vec::with_capacity(rest.len() + 1);
        full.push("add".to_string());
        full.extend(rest.iter().cloned());
        exec::run_command(program, &full)
    }
}

fn dispatch_git_reset_hard_origin(args: &[String]) -> ExitCode {
    let Some(branch) = args.first() else {
        eprintln!("Usage: grho <branch>");
        return ExitCode::from(2);
    };
    let mut full = Vec::with_capacity(args.len() + 2);
    full.push("reset".to_string());
    full.push("--hard".to_string());
    full.push(format!("origin/{branch}"));
    full.extend(args[1..].iter().cloned());
    exec::run_command("git", &full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn command_names_are_unique() {
        let mut seen = HashSet::new();
        for cmd in COMMANDS {
            assert!(
                seen.insert(cmd.name),
                "duplicate command name: {}",
                cmd.name
            );
        }
    }

    #[test]
    fn required_aliases_and_unix_commands_exist() {
        for name in [
            "ii", "open", "cls", "disk", "pfind", "pkill", "ipcfg", "gst", "bi", "ba", "bd", "br",
            "bs",
            "pi", "pa", "pr", "ns", "nb", "nr", "na", "gcl", "grhc", "gcmm", "grc", "grho", "gmg", "lg",
            "gnb", "gpl", "gph", "gfph", "pwd", "rm", "cat", "grep", "nano", "touch", "which",
            "head", "tail", "wc", "ls", "ll", "mkdir", "cp", "mv", "sudo", "clear",
        ] {
            assert!(find_command(name).is_some(), "missing command: {name}");
        }
    }

    #[test]
    fn os_builtin_commands_do_not_override_native_scope() {
        for name in ["rm", "cat", "pwd", "grep", "nano", "ls", "clear"] {
            assert_eq!(find_command(name).unwrap().scope, CommandScope::WindowsOnly);
        }
        assert_eq!(find_command("ii").unwrap().scope, CommandScope::UnixOnly);
        assert_eq!(find_command("cls").unwrap().scope, CommandScope::UnixOnly);
        assert_eq!(find_command("open").unwrap().scope, CommandScope::NotMacOs);
        assert_eq!(find_command("gst").unwrap().scope, CommandScope::All);
        assert_eq!(find_command("gcl").unwrap().scope, CommandScope::All);
    }

    #[test]
    fn forward_args_preserve_order() {
        let user = vec!["--short".to_string(), "-b".to_string()];
        let full = build_forward_args(&["status"], &user);
        assert_eq!(full, vec!["status", "--short", "-b"]);
    }
}
