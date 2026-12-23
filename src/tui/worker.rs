use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::tui::state::DiskEntry;
use crate::unix_disk_vol::{DiskVolume, collect_volumes};
use crate::unix_ipcfg_sys::{NetInterface, collect_interfaces};
use crate::unix_proc::{CpuSampler, ProcInfo, collect_processes_live};
use crate::unix_sys_usage::{SysUsage, SysUsageSampler};

pub enum WorkerEvent {
    Processes(Result<(Vec<ProcInfo>, SysUsage), String>),
    DiskShallow {
        scan_id: u64,
        cwd: PathBuf,
        volumes: Vec<DiskVolume>,
        entries: Vec<DiskEntry>,
        total: u64,
    },
    DiskFull {
        scan_id: u64,
        cwd: PathBuf,
        entries: Vec<DiskEntry>,
        total: u64,
    },
    Network(Result<Vec<NetInterface>, String>),
}

struct ProcRequest {
    reset_samplers: bool,
}

/// Quản lý luồng nền để việc chuyển tab và làm mới dữ liệu không bao giờ chặn luồng UI.
pub struct BgWorker {
    event_tx: Sender<WorkerEvent>,
    event_rx: Receiver<WorkerEvent>,
    proc_tx: Sender<ProcRequest>,
    disk_gen: Arc<AtomicU64>,
}

impl BgWorker {
    pub fn new() -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let (proc_tx, proc_rx) = mpsc::channel::<ProcRequest>();

        let proc_event_tx = event_tx.clone();
        thread::spawn(move || run_proc_worker(proc_rx, proc_event_tx));

        Self {
            event_tx,
            event_rx,
            proc_tx,
            disk_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.event_rx.try_recv().ok()
    }

    pub fn request_processes(&self, reset_samplers: bool) {
        let _ = self.proc_tx.send(ProcRequest { reset_samplers });
    }

    pub fn request_disk(&self, cwd: PathBuf) -> u64 {
        let scan_id = self.disk_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let active_gen = Arc::clone(&self.disk_gen);
        let tx = self.event_tx.clone();
        thread::spawn(move || run_disk_scan(cwd, scan_id, active_gen, tx));
        scan_id
    }

    pub fn request_network(&self) {
        let tx = self.event_tx.clone();
        thread::spawn(move || {
            let res = collect_interfaces().map(|mut list| {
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
                list
            });
            let _ = tx.send(WorkerEvent::Network(res));
        });
    }
}

fn run_proc_worker(rx: Receiver<ProcRequest>, tx: Sender<WorkerEvent>) {
    let mut cpu_sampler = CpuSampler::default();
    let mut sys_sampler = SysUsageSampler::default();
    let self_pid = std::process::id();

    while let Ok(mut req) = rx.recv() {
        // Gộp các yêu cầu tồn đọng để không chạy thừa khi người dùng bấm nhanh.
        while let Ok(next) = rx.try_recv() {
            req.reset_samplers |= next.reset_samplers;
        }
        if req.reset_samplers {
            cpu_sampler.reset();
            sys_sampler.reset();
        }
        let result = collect_processes_live(&mut cpu_sampler).map(|list| {
            let procs: Vec<ProcInfo> = list.into_iter().filter(|p| p.pid != self_pid).collect();
            let sum_cpu: f64 = procs.iter().map(|p| p.cpu_pct).sum();
            let usage = sys_sampler.sample(sum_cpu);
            (procs, usage)
        });
        if tx.send(WorkerEvent::Processes(result)).is_err() {
            break;
        }
    }
}

fn run_disk_scan(
    cwd: PathBuf,
    scan_id: u64,
    active_gen: Arc<AtomicU64>,
    tx: Sender<WorkerEvent>,
) {
    let volumes = collect_volumes(false).unwrap_or_default();
    let mut shallow_entries = Vec::new();
    let mut shallow_total = 0u64;

    if let Ok(rd) = fs::read_dir(&cwd) {
        for entry in rd.flatten() {
            if active_gen.load(Ordering::Relaxed) != scan_id {
                return;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            let is_dir = meta.is_dir() && !meta.file_type().is_symlink();
            let sz = if is_dir { 0 } else { meta.len() };
            shallow_total = shallow_total.saturating_add(sz);
            shallow_entries.push(DiskEntry {
                name,
                path: p,
                size: sz,
                is_dir,
            });
        }
    }

    shallow_entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| b.size.cmp(&a.size))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    if tx
        .send(WorkerEvent::DiskShallow {
            scan_id,
            cwd: cwd.clone(),
            volumes,
            entries: shallow_entries.clone(),
            total: shallow_total,
        })
        .is_err()
    {
        return;
    }

    // Pha 2: tính dung lượng từng thư mục con ở nền, tự huỷ nếu người dùng đổi thư mục.
    let mut full_entries = shallow_entries;
    let mut full_total = 0u64;
    for entry in &mut full_entries {
        if active_gen.load(Ordering::Relaxed) != scan_id {
            return;
        }
        if entry.is_dir {
            entry.size = calc_dir_size_cancellable(&entry.path, &active_gen, scan_id);
        }
        full_total = full_total.saturating_add(entry.size);
    }

    if active_gen.load(Ordering::Relaxed) != scan_id {
        return;
    }

    full_entries.sort_by_key(|e| Reverse(e.size));
    let _ = tx.send(WorkerEvent::DiskFull {
        scan_id,
        cwd,
        entries: full_entries,
        total: full_total,
    });
}

fn calc_dir_size_cancellable(dir: &Path, active_gen: &AtomicU64, scan_id: u64) -> u64 {
    if active_gen.load(Ordering::Relaxed) != scan_id {
        return 0;
    }
    #[cfg(target_os = "linux")]
    if matches!(dir.to_str(), Some("/proc" | "/sys" | "/dev" | "/run")) {
        return 0;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in rd.flatten() {
        if active_gen.load(Ordering::Relaxed) != scan_id {
            return total;
        }
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            total = total.saturating_add(calc_dir_size_cancellable(&p, active_gen, scan_id));
        } else {
            total = total.saturating_add(meta.len());
        }
    }
    total
}
