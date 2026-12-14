use crate::commands::CommandScope;

#[derive(Clone, Copy)]
pub struct FlagSpec {
    pub short: Option<&'static str>,
    pub long: Option<&'static str>,
    pub desc: &'static str,
}

#[derive(Clone, Copy)]
pub enum ArgKind {
    None,
    Files,
    Dirs,
    Commands,
}

#[derive(Clone, Copy)]
pub struct CompletionSpec {
    pub name: &'static str,
    pub scope: CommandScope,
    pub arg_kind: ArgKind,
    pub flags: &'static [FlagSpec],
    pub subcommands: &'static [(&'static str, &'static str)],
}

const fn flag(
    short: Option<&'static str>,
    long: Option<&'static str>,
    desc: &'static str,
) -> FlagSpec {
    FlagSpec { short, long, desc }
}

const DISK_FLAGS: &[FlagSpec] = &[
    flag(Some("-a"), Some("--all"), "List main drives and partitions"),
    flag(None, Some("--all-fs"), "Include virtual/system filesystems"),
    flag(Some("-c"), Some("--check"), "Check size of current dir, path, or file"),
    flag(Some("-t"), Some("--top"), "Show top N largest items (default: 10)"),
    flag(Some("-s"), Some("--summary"), "Only print total size"),
    flag(Some("-l"), Some("--largest"), "Find top N largest individual files"),
    flag(None, Some("--no-color"), "Disable ANSI colors"),
    flag(Some("-h"), Some("--help"), "Show help"),
];

const PKG_ADD_FLAGS: &[FlagSpec] = &[flag(Some("-D"), Some("--dev"), "Install to devDependencies")];

const RM_FLAGS: &[FlagSpec] = &[
    flag(Some("-r"), Some("--recursive"), "Remove directories recursively"),
    flag(Some("-f"), Some("--force"), "Ignore missing files and readonly flags"),
    flag(Some("-rf"), None, "Remove recursively and forcefully"),
    flag(Some("-v"), Some("--verbose"), "Explain what is being done"),
    flag(Some("-d"), Some("--dir"), "Remove empty directories"),
];

const CAT_FLAGS: &[FlagSpec] = &[
    flag(Some("-n"), None, "Number all output lines"),
    flag(Some("-b"), None, "Number non-empty output lines"),
    flag(Some("-E"), None, "Display $ at end of each line"),
];

const GREP_FLAGS: &[FlagSpec] = &[
    flag(Some("-i"), None, "Ignore case distinctions"),
    flag(Some("-n"), None, "Print line number with output lines"),
    flag(Some("-r"), None, "Search directories recursively"),
    flag(Some("-v"), None, "Select non-matching lines"),
    flag(Some("-c"), None, "Print only a count of matching lines"),
    flag(Some("-l"), None, "Print only names of files with matches"),
    flag(Some("-F"), None, "Interpret pattern as fixed string"),
    flag(Some("-w"), None, "Match whole words only"),
];

const LS_FLAGS: &[FlagSpec] = &[
    flag(Some("-a"), None, "Include hidden entries starting with ."),
    flag(Some("-l"), None, "Use a long listing format"),
    flag(Some("-h"), None, "Print human-readable sizes"),
    flag(Some("-1"), None, "List one entry per line"),
];

const MKDIR_FLAGS: &[FlagSpec] = &[
    flag(Some("-p"), Some("--parents"), "Create parent directories as needed"),
    flag(Some("-v"), Some("--verbose"), "Print a message for each created directory"),
];

const CP_FLAGS: &[FlagSpec] = &[
    flag(Some("-r"), None, "Copy directories recursively"),
    flag(Some("-f"), None, "Force overwrite"),
    flag(Some("-v"), None, "Explain what is being done"),
];

const MV_FLAGS: &[FlagSpec] = &[
    flag(Some("-f"), None, "Force overwrite"),
    flag(Some("-v"), None, "Explain what is being done"),
];

const HEAD_FLAGS: &[FlagSpec] = &[flag(Some("-n"), None, "Print the first N lines")];

const TAIL_FLAGS: &[FlagSpec] = &[
    flag(Some("-n"), None, "Print the last N lines"),
    flag(Some("-f"), Some("--follow"), "Output appended data as the file grows"),
];

const WC_FLAGS: &[FlagSpec] = &[
    flag(Some("-l"), None, "Print the newline counts"),
    flag(Some("-w"), None, "Print the word counts"),
    flag(Some("-c"), None, "Print the byte counts"),
];

const SUDO_FLAGS: &[FlagSpec] = &[
    flag(Some("-i"), None, "Open an elevated shell in current directory"),
    flag(Some("-s"), None, "Open an elevated shell"),
    flag(Some("-n"), Some("--new-window"), "Run command in a separate elevated window"),
];

const NANO_FLAGS: &[FlagSpec] = &[flag(None, Some("--notepad"), "Open file with Windows Notepad")];
const WHICH_FLAGS: &[FlagSpec] = &[flag(Some("-a"), Some("--all"), "Print all matching paths")];

const MAIN_FLAGS: &[FlagSpec] = &[
    flag(None, Some("--dir"), "Custom install directory"),
    flag(None, Some("--no-path"), "Do not modify PATH"),
    flag(None, Some("--no-profile"), "Do not modify PowerShell profile"),
    flag(Some("-f"), Some("--force"), "Overwrite non-managed files"),
];

const PFIND_FLAGS: &[FlagSpec] = &[
    flag(Some("-p"), Some("--port"), "Filter processes listening on port N"),
    flag(Some("-P"), Some("--ports"), "Only show processes with open listening ports"),
    flag(Some("-s"), Some("--sort"), "Sort by cpu, ram, pid, or name"),
    flag(Some("-t"), Some("--top"), "Limit output rows"),
    flag(Some("-a"), Some("--all"), "Show all processes"),
    flag(None, Some("--no-color"), "Disable ANSI colors"),
    flag(Some("-h"), Some("--help"), "Show help"),
];

const KILL_FLAGS: &[FlagSpec] = &[
    flag(Some("-p"), Some("--port"), "Kill process(es) listening on given port(s)"),
    flag(Some("-9"), None, "Force kill immediately (SIGKILL / /F)"),
    flag(Some("-f"), Some("--force"), "Force kill immediately"),
    flag(Some("-h"), Some("--help"), "Show help"),
];

const IPCFG_FLAGS: &[FlagSpec] = &[
    flag(Some("-a"), Some("--all"), "Show all interfaces & full details (most-used fields first)"),
    flag(Some("-4"), Some("--ipv4"), "Print primary IPv4 address only"),
    flag(Some("-6"), Some("--ipv6"), "Print primary IPv6 address only"),
    flag(None, Some("--no-color"), "Disable ANSI colors"),
    flag(Some("-h"), Some("--help"), "Show help"),
];

const MAIN_SUBCOMMANDS: &[(&str, &str)] = &[
    ("install", "Install binx, link commands, configure PATH & auto-hook"),
    ("uninstall", "Remove managed commands and PATH/hook entries"),
    ("status", "Inspect install directory, PATH and shadowed aliases"),
    ("doctor", "Alias for status"),
    ("list", "List all built-in commands"),
    ("run", "Run a built-in command directly"),
    ("hook", "Print thin shell hook for live completions (zsh|bash|fish|pwsh)"),
    ("version", "Print version"),
    ("help", "Show help"),
];

const fn spec(
    name: &'static str,
    scope: CommandScope,
    arg_kind: ArgKind,
    flags: &'static [FlagSpec],
) -> CompletionSpec {
    CompletionSpec {
        name,
        scope,
        arg_kind,
        flags,
        subcommands: &[],
    }
}

pub const SPECS: &[CompletionSpec] = &[
    CompletionSpec {
        name: "binx",
        scope: CommandScope::All,
        arg_kind: ArgKind::None,
        flags: MAIN_FLAGS,
        subcommands: MAIN_SUBCOMMANDS,
    },
    spec("disk", CommandScope::All, ArgKind::Files, DISK_FLAGS),
    spec("pfind", CommandScope::All, ArgKind::None, PFIND_FLAGS),
    spec("pkill", CommandScope::All, ArgKind::None, KILL_FLAGS),
    spec("ipcfg", CommandScope::All, ArgKind::None, IPCFG_FLAGS),
    spec("ii", CommandScope::UnixOnly, ArgKind::Files, &[]),
    spec("open", CommandScope::NotMacOs, ArgKind::Files, &[]),
    spec("ba", CommandScope::All, ArgKind::None, PKG_ADD_FLAGS),
    spec("pa", CommandScope::All, ArgKind::None, PKG_ADD_FLAGS),
    spec("na", CommandScope::All, ArgKind::None, PKG_ADD_FLAGS),
    spec("rm", CommandScope::WindowsOnly, ArgKind::Files, RM_FLAGS),
    spec("cat", CommandScope::WindowsOnly, ArgKind::Files, CAT_FLAGS),
    spec("grep", CommandScope::WindowsOnly, ArgKind::Files, GREP_FLAGS),
    spec("ls", CommandScope::WindowsOnly, ArgKind::Files, LS_FLAGS),
    spec("ll", CommandScope::WindowsOnly, ArgKind::Files, LS_FLAGS),
    spec("mkdir", CommandScope::WindowsOnly, ArgKind::Dirs, MKDIR_FLAGS),
    spec("cp", CommandScope::WindowsOnly, ArgKind::Files, CP_FLAGS),
    spec("mv", CommandScope::WindowsOnly, ArgKind::Files, MV_FLAGS),
    spec("touch", CommandScope::WindowsOnly, ArgKind::Files, &[]),
    spec("head", CommandScope::WindowsOnly, ArgKind::Files, HEAD_FLAGS),
    spec("tail", CommandScope::WindowsOnly, ArgKind::Files, TAIL_FLAGS),
    spec("wc", CommandScope::WindowsOnly, ArgKind::Files, WC_FLAGS),
    spec("nano", CommandScope::WindowsOnly, ArgKind::Files, NANO_FLAGS),
    spec("which", CommandScope::WindowsOnly, ArgKind::Commands, WHICH_FLAGS),
    spec("sudo", CommandScope::WindowsOnly, ArgKind::Commands, SUDO_FLAGS),
];
