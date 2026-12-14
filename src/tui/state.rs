use std::cmp::Reverse;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::commands::{COMMANDS, CommandSpec};
use crate::completions::{Candidate, compute_candidates};
use crate::unix_disk_vol::{DiskVolume, collect_volumes};
use crate::unix_ipcfg_sys::{NetInterface, collect_interfaces};
use crate::unix_pfind::fuzzy_score;
use crate::unix_proc::{CpuSampler, ProcInfo, collect_processes_live};
use crate::unix_sys_usage::{SysUsage, SysUsageSampler};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Commands,
    Processes,
    Disk,
    Network,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProcSort {
    Cpu,
    Ram,
    Pid,
    Name,
}

impl ProcSort {
    pub fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Ram,
            Self::Ram => Self::Pid,
            Self::Pid => Self::Name,
            Self::Name => Self::Cpu,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Pid => "PID",
            Self::Name => "Name",
        }
    }
}

pub struct ArgPrompt {
    pub cmd_name: String,
    pub input: String,
    pub suggestions: Vec<Candidate>,
    pub selected_suggestion: usize,
}

impl ArgPrompt {
    pub fn new(cmd_name: &str) -> Self {
        let mut prompt = Self {
            cmd_name: cmd_name.to_string(),
            input: String::new(),
            suggestions: Vec::new(),
            selected_suggestion: 0,
        };
        prompt.refresh_suggestions();
        prompt
    }

    pub fn refresh_suggestions(&mut self) {
        let words = split_input_words(&self.input);
        self.suggestions = compute_candidates(&self.cmd_name, &words);
        if self.suggestions.is_empty() {
            self.selected_suggestion = 0;
        } else if self.selected_suggestion >= self.suggestions.len() {
            self.selected_suggestion = self.suggestions.len() - 1;
        }
    }

    pub fn apply_selected_suggestion(&mut self) {
        let Some(cand) = self.suggestions.get(self.selected_suggestion) else {
            return;
        };
        let replacement = cand.value.clone();
        if self.input.ends_with(' ') || self.input.is_empty() {
            self.input.push_str(&replacement);
        } else if let Some(last_space) = self.input.rfind(' ') {
            self.input.truncate(last_space + 1);
            self.input.push_str(&replacement);
        } else {
            self.input = replacement;
        }
        if !self.input.ends_with('/') && !self.input.ends_with('\\') {
            self.input.push(' ');
        }
        self.refresh_suggestions();
    }
}

pub struct KillConfirm {
    pub pid: u32,
    pub name: String,
    pub ports: Vec<u16>,
    pub force_default: bool,
}

pub enum Modal {
    None,
    Help,
    ArgInput(ArgPrompt),
    KillConfirm(KillConfirm),
}

pub struct DiskEntry {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

pub struct AppState {
    pub tab: ActiveTab,
    pub focus: FocusPane,
    pub modal: Modal,
    pub status_msg: String,

    // Commands tab
    pub cmd_filter: String,
    pub cmd_filtering: bool,
    pub cmd_selected: usize,
    pub last_cmd_title: String,
    pub last_cmd_output: Vec<String>,
    pub output_scroll: u16,

    // Processes tab
    pub procs_all: Vec<ProcInfo>,
    pub cpu_sampler: CpuSampler,
    pub sys_usage_sampler: SysUsageSampler,
    pub sys_usage: SysUsage,
    pub proc_filter: String,
    pub proc_filtering: bool,
    pub proc_only_ports: bool,
    pub proc_frozen: bool,
    pub proc_sort: ProcSort,
    pub proc_selected: usize,

    // Disk tab
    pub volumes: Vec<DiskVolume>,
    pub disk_cwd: PathBuf,
    pub disk_entries: Vec<DiskEntry>,
    pub disk_total_size: u64,
    pub disk_selected: usize,
    pub disk_loaded: bool,

    // Network tab
    pub ifaces: Vec<NetInterface>,
    pub net_show_all: bool,
    pub net_selected: usize,
    pub net_loaded: bool,
}

impl AppState {
    pub fn new() -> Self {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            tab: ActiveTab::Commands,
            focus: FocusPane::Left,
            modal: Modal::None,
            status_msg: String::new(),

            cmd_filter: String::new(),
            cmd_filtering: false,
            cmd_selected: 0,
            last_cmd_title: "Output".to_string(),
            last_cmd_output: vec!["(no command output yet)".to_string()],
            output_scroll: 0,

            procs_all: Vec::new(),
            cpu_sampler: CpuSampler::default(),
            sys_usage_sampler: SysUsageSampler::default(),
            sys_usage: SysUsage::default(),
            proc_filter: String::new(),
            proc_filtering: false,
            proc_only_ports: false,
            proc_frozen: false,
            proc_sort: ProcSort::Cpu,
            proc_selected: 0,

            volumes: Vec::new(),
            disk_cwd: cwd,
            disk_entries: Vec::new(),
            disk_total_size: 0,
            disk_selected: 0,
            disk_loaded: false,

            ifaces: Vec::new(),
            net_show_all: false,
            net_selected: 0,
            net_loaded: false,
        }
    }

    pub fn switch_tab(&mut self, tab: ActiveTab) {
        self.tab = tab;
        self.focus = FocusPane::Left;
        self.cmd_filtering = false;
        self.proc_filtering = false;
        match tab {
            ActiveTab::Commands => {}
            ActiveTab::Processes => {
                self.cpu_sampler.reset();
                self.sys_usage_sampler.reset();
                self.refresh_processes();
            }
            ActiveTab::Disk => {
                if !self.disk_loaded {
                    self.refresh_disk();
                }
            }
            ActiveTab::Network => {
                if !self.net_loaded {
                    self.refresh_network();
                }
            }
        }
    }

    pub fn filtered_commands(&self) -> Vec<&'static CommandSpec> {
        let q = self.cmd_filter.trim().to_ascii_lowercase();
        COMMANDS
            .iter()
            .filter(|c| c.scope.enabled_on_current_os())
            .filter(|c| {
                if q.is_empty() {
                    return true;
                }
                c.name.to_ascii_lowercase().contains(&q)
                    || c.group.to_ascii_lowercase().contains(&q)
                    || c.summary.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn selected_command(&self) -> Option<&'static CommandSpec> {
        let list = self.filtered_commands();
        list.get(self.cmd_selected).copied()
    }

    pub fn clamp_selections(&mut self) {
        let cmd_len = self.filtered_commands().len();
        if cmd_len == 0 {
            self.cmd_selected = 0;
        } else if self.cmd_selected >= cmd_len {
            self.cmd_selected = cmd_len - 1;
        }

        let proc_len = self.filtered_processes().len();
        if proc_len == 0 {
            self.proc_selected = 0;
        } else if self.proc_selected >= proc_len {
            self.proc_selected = proc_len - 1;
        }

        if self.disk_entries.is_empty() {
            self.disk_selected = 0;
        } else if self.disk_selected >= self.disk_entries.len() {
            self.disk_selected = self.disk_entries.len() - 1;
        }

        let net_len = self.visible_interfaces().len();
        if net_len == 0 {
            self.net_selected = 0;
        } else if self.net_selected >= net_len {
            self.net_selected = net_len - 1;
        }
    }

    pub fn refresh_processes(&mut self) {
        let selected_pid = self
            .filtered_processes()
            .get(self.proc_selected)
            .map(|p| p.pid);

        match collect_processes_live(&mut self.cpu_sampler) {
            Ok(list) => {
                let self_pid = std::process::id();
                self.procs_all = list.into_iter().filter(|p| p.pid != self_pid).collect();
                let sum_cpu: f64 = self.procs_all.iter().map(|p| p.cpu_pct).sum();
                self.sys_usage = self.sys_usage_sampler.sample(sum_cpu);
                if let Some(pid) = selected_pid
                    && let Some(pos) = self.filtered_processes().iter().position(|p| p.pid == pid)
                {
                    self.proc_selected = pos;
                }
                self.status_msg = format!("{} processes (live 1s)", self.procs_all.len());
            }
            Err(err) => {
                self.status_msg = format!("Process error: {err}");
            }
        }
        self.clamp_selections();
    }

    pub fn filtered_processes(&self) -> Vec<&ProcInfo> {
        let q = self.proc_filter.trim();
        let mut items: Vec<(i32, &ProcInfo)> = self
            .procs_all
            .iter()
            .filter(|p| !self.proc_only_ports || !p.ports.is_empty())
            .filter_map(|p| {
                if q.is_empty() {
                    return Some((0, p));
                }
                let s1 = fuzzy_score(q, &p.name);
                let s2 = fuzzy_score(q, &p.cmdline).map(|s| s - 30);
                match (s1, s2) {
                    (Some(a), Some(b)) => Some((a.max(b), p)),
                    (Some(a), None) => Some((a, p)),
                    (None, Some(b)) => Some((b, p)),
                    (None, None) => None,
                }
            })
            .collect();

        if !q.is_empty() {
            items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.ram_bytes.cmp(&a.1.ram_bytes)));
        } else {
            match self.proc_sort {
                ProcSort::Cpu => items.sort_by(|a, b| {
                    b.1.cpu_pct
                        .total_cmp(&a.1.cpu_pct)
                        .then_with(|| b.1.ram_bytes.cmp(&a.1.ram_bytes))
                }),
                ProcSort::Ram => items.sort_by_key(|a| Reverse(a.1.ram_bytes)),
                ProcSort::Pid => items.sort_by_key(|a| a.1.pid),
                ProcSort::Name => items.sort_by_key(|a| a.1.name.to_ascii_lowercase()),
            }
        }
        items.into_iter().map(|(_, p)| p).collect()
    }

    pub fn refresh_disk(&mut self) {
        self.volumes = collect_volumes(false).unwrap_or_default();
        let mut entries = Vec::new();
        let mut total = 0u64;
        if let Ok(rd) = fs::read_dir(&self.disk_cwd) {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(meta) = fs::symlink_metadata(&p) else {
                    continue;
                };
                let is_dir = meta.is_dir() && !meta.file_type().is_symlink();
                let sz = if is_dir {
                    calc_dir_size(&p)
                } else {
                    meta.len()
                };
                total += sz;
                entries.push(DiskEntry {
                    name,
                    path: p,
                    size: sz,
                    is_dir,
                });
            }
        }
        entries.sort_by_key(|e| Reverse(e.size));
        self.disk_entries = entries;
        self.disk_total_size = total;
        self.disk_selected = 0;
        self.disk_loaded = true;
        self.status_msg = format!(
            "Disk: {} ({} items)",
            self.disk_cwd.display(),
            self.disk_entries.len()
        );
    }

    pub fn refresh_network(&mut self) {
        match collect_interfaces() {
            Ok(mut list) => {
                list.sort_by_key(|iface| {
                    let rank = if iface.is_primary() {
                        if iface.gateway.is_some() { 0 } else { 1 }
                    } else if iface.is_up() && !iface.is_loopback {
                        2
                    } else if iface.is_loopback {
                        3
                    } else {
                        4
                    };
                    (rank, iface.name.to_ascii_lowercase())
                });
                self.ifaces = list;
                self.net_loaded = true;
                self.status_msg = format!("Loaded {} network interface(s)", self.ifaces.len());
            }
            Err(err) => {
                self.status_msg = format!("Network error: {err}");
            }
        }
        self.clamp_selections();
    }

    pub fn visible_interfaces(&self) -> Vec<&NetInterface> {
        if self.net_show_all {
            self.ifaces.iter().collect()
        } else {
            let primary: Vec<&NetInterface> = self.ifaces.iter().filter(|i| i.is_primary()).collect();
            if primary.is_empty() {
                self.ifaces.iter().collect()
            } else {
                primary
            }
        }
    }

    pub fn execute_binx_command(&mut self, cmd_name: &str, raw_args: &str) {
        let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("binx"));
        let parsed = parse_shell_like_args(raw_args);
        let mut full_args = vec!["run".to_string(), cmd_name.to_string()];
        full_args.extend(parsed.iter().cloned());

        self.last_cmd_title = if raw_args.trim().is_empty() {
            format!("Output: {cmd_name}")
        } else {
            format!("Output: {cmd_name} {}", raw_args.trim())
        };
        self.output_scroll = 0;

        match Command::new(&exe).args(&full_args).output() {
            Ok(out) => {
                let mut lines = Vec::new();
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                for line in stdout.lines() {
                    lines.push(strip_ansi_codes(line));
                }
                for line in stderr.lines() {
                    lines.push(format!("[err] {}", strip_ansi_codes(line)));
                }
                if lines.is_empty() {
                    lines.push("(command finished with no output)".to_string());
                }
                self.last_cmd_output = lines;
                let code = out.status.code().unwrap_or(-1);
                self.status_msg = format!("Ran '{cmd_name}' (exit {code})");
            }
            Err(err) => {
                self.last_cmd_output = vec![format!("Failed to execute '{cmd_name}': {err}")];
                self.status_msg = format!("Failed to run '{cmd_name}'");
            }
        }
    }
}

pub fn command_needs_args(name: &str) -> bool {
    matches!(
        name,
        "ba" | "bd"
            | "br"
            | "pa"
            | "pr"
            | "nr"
            | "na"
            | "gcl"
            | "grhc"
            | "gcmm"
            | "grc"
            | "grho"
            | "gmg"
            | "gnb"
            | "pkill"
            | "rm"
            | "cat"
            | "grep"
            | "touch"
            | "which"
            | "head"
            | "tail"
            | "wc"
            | "mkdir"
            | "cp"
            | "mv"
            | "nano"
            | "sudo"
    )
}

fn split_input_words(input: &str) -> Vec<String> {
    let mut words = parse_shell_like_args(input);
    if input.is_empty() || input.ends_with(' ') {
        words.push(String::new());
    }
    words
}

pub fn parse_shell_like_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut curr = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';

    for ch in input.chars() {
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            } else {
                curr.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch.is_whitespace() {
            if !curr.is_empty() {
                out.push(std::mem::take(&mut curr));
            }
        } else {
            curr.push(ch);
        }
    }
    if !curr.is_empty() {
        out.push(curr);
    }
    out
}

fn calc_dir_size(dir: &Path) -> u64 {
    #[cfg(target_os = "linux")]
    if matches!(dir.to_str(), Some("/proc" | "/sys" | "/dev" | "/run")) {
        return 0;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            total += calc_dir_size(&p);
        } else {
            total += meta.len();
        }
    }
    total
}

fn strip_ansi_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
