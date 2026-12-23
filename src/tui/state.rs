use std::cmp::Reverse;
use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::commands::{COMMANDS, CommandSpec};
use crate::fuzzy::fuzzy_score_process;
use crate::tui::clipboard::copy_to_clipboard;
use crate::tui::worker::{BgWorker, WorkerEvent};
use crate::unix_disk_vol::DiskVolume;
use crate::unix_ipcfg_sys::NetInterface;
use crate::unix_proc::ProcInfo;
use crate::unix_sys_usage::SysUsage;

pub use crate::tui::types::{
    ActiveTab, ArgPrompt, DiskEntry, FocusPane, KillConfirm, Modal, ProcSort, command_needs_args,
    parse_shell_like_args, strip_ansi_codes,
};

pub struct AppState {
    worker: BgWorker,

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
    pub sys_usage: SysUsage,
    pub proc_filter: String,
    pub proc_filtering: bool,
    pub proc_only_ports: bool,
    pub proc_frozen: bool,
    pub proc_sort: ProcSort,
    pub proc_selected: usize,
    pub proc_detail_scroll: u16,
    pub proc_loaded: bool,
    pub proc_loading: bool,

    // Disk tab
    pub volumes: Vec<DiskVolume>,
    pub disk_vol_selected: usize,
    pub disk_cwd: PathBuf,
    pub disk_entries: Vec<DiskEntry>,
    pub disk_total_size: u64,
    pub disk_selected: usize,
    pub disk_loaded: bool,
    pub disk_loading: bool,
    disk_scan_id: u64,

    // Network tab
    pub ifaces: Vec<NetInterface>,
    pub net_show_all: bool,
    pub net_selected: usize,
    pub net_detail_scroll: u16,
    pub net_loaded: bool,
    pub net_loading: bool,
}

impl AppState {
    pub fn new() -> Self {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            worker: BgWorker::new(),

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
            sys_usage: SysUsage::default(),
            proc_filter: String::new(),
            proc_filtering: false,
            proc_only_ports: false,
            proc_frozen: false,
            proc_sort: ProcSort::Cpu,
            proc_selected: 0,
            proc_detail_scroll: 0,
            proc_loaded: false,
            proc_loading: false,

            volumes: Vec::new(),
            disk_vol_selected: 0,
            disk_cwd: cwd,
            disk_entries: Vec::new(),
            disk_total_size: 0,
            disk_selected: 0,
            disk_loaded: false,
            disk_loading: false,
            disk_scan_id: 0,

            ifaces: Vec::new(),
            net_show_all: false,
            net_selected: 0,
            net_detail_scroll: 0,
            net_loaded: false,
            net_loading: false,
        }
    }

    /// Chuyển tab tức thì, đẩy công việc tải dữ liệu xuống luồng nền.
    pub fn switch_tab(&mut self, tab: ActiveTab) {
        self.tab = tab;
        self.focus = FocusPane::Left;
        self.cmd_filtering = false;
        self.proc_filtering = false;
        self.proc_detail_scroll = 0;
        self.net_detail_scroll = 0;
        match tab {
            ActiveTab::Commands => {}
            ActiveTab::Processes => {
                if !self.proc_frozen || !self.proc_loaded {
                    self.request_processes_refresh(true);
                }
            }
            ActiveTab::Disk => {
                if !self.disk_loaded && !self.disk_loading {
                    self.request_disk_refresh();
                }
            }
            ActiveTab::Network => {
                if !self.net_loaded && !self.net_loading {
                    self.request_network_refresh();
                }
            }
        }
    }

    pub fn request_processes_refresh(&mut self, reset_samplers: bool) {
        if self.proc_loading && !reset_samplers {
            return;
        }
        self.proc_loading = true;
        if !self.proc_loaded {
            self.status_msg = "Loading processes".to_string();
        }
        self.worker.request_processes(reset_samplers);
    }

    pub fn request_disk_refresh(&mut self) {
        self.disk_loading = true;
        self.disk_scan_id = self.worker.request_disk(self.disk_cwd.clone());
        self.status_msg = format!("Scanning {}", self.disk_cwd.display());
    }

    pub fn request_network_refresh(&mut self) {
        self.net_loading = true;
        if !self.net_loaded {
            self.status_msg = "Loading network interfaces".to_string();
        }
        self.worker.request_network();
    }

    /// Nhận mọi kết quả hoàn thành từ worker nền mà không chặn UI.
    pub fn poll_worker(&mut self) -> bool {
        let mut updated = false;
        while let Some(ev) = self.worker.try_recv() {
            updated = true;
            match ev {
                WorkerEvent::Processes(res) => {
                    self.proc_loading = false;
                    self.apply_processes_result(res);
                }
                WorkerEvent::DiskShallow {
                    scan_id,
                    cwd,
                    volumes,
                    entries,
                    total,
                } => {
                    if scan_id == self.disk_scan_id {
                        self.volumes = volumes;
                        self.disk_entries = entries;
                        self.disk_total_size = total;
                        self.disk_selected = 0;
                        self.disk_loaded = true;
                        self.status_msg = format!(
                            "Scanning sizes in {} ({} items)",
                            cwd.display(),
                            self.disk_entries.len()
                        );
                    }
                }
                WorkerEvent::DiskFull {
                    scan_id,
                    cwd,
                    entries,
                    total,
                } => {
                    if scan_id == self.disk_scan_id {
                        let selected_path = self
                            .disk_entries
                            .get(self.disk_selected)
                            .map(|e| e.path.clone());
                        self.disk_entries = entries;
                        self.disk_total_size = total;
                        self.disk_loaded = true;
                        self.disk_loading = false;
                        if let Some(path) = selected_path
                            && let Some(pos) = self.disk_entries.iter().position(|e| e.path == path)
                        {
                            self.disk_selected = pos;
                        }
                        self.clamp_selections();
                        self.status_msg = format!(
                            "Disk: {} ({} items)",
                            cwd.display(),
                            self.disk_entries.len()
                        );
                    }
                }
                WorkerEvent::Network(res) => {
                    self.net_loading = false;
                    match res {
                        Ok(list) => {
                            self.ifaces = list;
                            self.net_loaded = true;
                            self.status_msg =
                                format!("Loaded {} network interface(s)", self.ifaces.len());
                        }
                        Err(err) => {
                            self.status_msg = format!("Network error: {err}");
                        }
                    }
                    self.clamp_selections();
                }
            }
        }
        updated
    }

    fn apply_processes_result(&mut self, res: Result<(Vec<ProcInfo>, SysUsage), String>) {
        if self.proc_frozen && self.proc_loaded {
            return;
        }
        let selected_pid = self
            .filtered_processes()
            .get(self.proc_selected)
            .map(|p| p.pid);

        match res {
            Ok((procs, usage)) => {
                self.procs_all = procs;
                self.sys_usage = usage;
                self.proc_loaded = true;
                if let Some(pid) = selected_pid
                    && let Some(pos) = self.filtered_processes().iter().position(|p| p.pid == pid)
                {
                    self.proc_selected = pos;
                }
                if !self.proc_frozen {
                    self.status_msg = format!("{} processes (live 1s)", self.procs_all.len());
                }
            }
            Err(err) => {
                self.status_msg = format!("Process error: {err}");
            }
        }
        self.clamp_selections();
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

        if self.volumes.is_empty() {
            self.disk_vol_selected = 0;
        } else if self.disk_vol_selected >= self.volumes.len() {
            self.disk_vol_selected = self.volumes.len() - 1;
        }

        let net_len = self.visible_interfaces().len();
        if net_len == 0 {
            self.net_selected = 0;
        } else if self.net_selected >= net_len {
            self.net_selected = net_len - 1;
        }
    }

    pub fn copy_text(&mut self, label: &str, text: &str) {
        match copy_to_clipboard(text) {
            Ok(()) => {
                self.status_msg = format!("Copied {label} to clipboard");
            }
            Err(err) => {
                self.status_msg = format!("Copy failed: {err}");
            }
        }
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
                fuzzy_score_process(q, &p.name, &p.proc_type, &p.cmdline, &p.ports)
                    .map(|s| (s, p))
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

    pub fn visible_interfaces(&self) -> Vec<&NetInterface> {
        if self.net_show_all {
            self.ifaces.iter().collect()
        } else {
            let primary: Vec<&NetInterface> =
                self.ifaces.iter().filter(|i| i.is_primary()).collect();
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
