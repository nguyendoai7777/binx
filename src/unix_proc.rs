use std::collections::HashMap;
use std::process::Command;
use std::sync::OnceLock;
use std::thread;

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(windows)]
use std::time::Instant;

use crate::unix_proc_name::resolve_name_and_type;

#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub proc_type: String,
    pub cmdline: String,
    pub cpu_pct: f64,
    pub ram_bytes: u64,
    pub gpu_mem: Option<String>,
    pub ports: Vec<u16>,
}

/// Bộ đo % CPU tức thời chuẩn 0%–100% (tính theo tổng CPU toàn máy, giống Task Manager / Mission Center).
#[derive(Default)]
pub struct CpuSampler {
    #[cfg(target_os = "linux")]
    prev_total_ticks: Option<u64>,
    #[cfg(target_os = "linux")]
    prev_proc_ticks: HashMap<u32, u64>,
    #[cfg(windows)]
    prev_instant: Option<Instant>,
    #[cfg(windows)]
    prev_cpu_secs: HashMap<u32, f64>,
}

impl CpuSampler {
    pub fn reset(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.prev_total_ticks = None;
            self.prev_proc_ticks.clear();
        }
        #[cfg(windows)]
        {
            self.prev_instant = None;
            self.prev_cpu_secs.clear();
        }
    }
}

fn logical_cpu_count() -> f64 {
    thread::available_parallelism()
        .map(|n| n.get() as f64)
        .unwrap_or(1.0)
        .max(1.0)
}

pub fn collect_processes() -> Result<Vec<ProcInfo>, String> {
    let mut procs = collect_base_processes()?;
    let port_map = collect_listening_ports();
    let gpu_map = collect_gpu_usage();

    for p in &mut procs {
        if let Some(ports) = port_map.get(&p.pid) {
            p.ports = ports.clone();
        }
        if let Some(gpu) = gpu_map.get(&p.pid) {
            p.gpu_mem = Some(gpu.clone());
        }
    }
    Ok(procs)
}

pub fn collect_processes_live(sampler: &mut CpuSampler) -> Result<Vec<ProcInfo>, String> {
    let mut procs = collect_processes()?;
    apply_live_cpu_sample(&mut procs, sampler);
    Ok(procs)
}

#[cfg(target_os = "linux")]
fn apply_live_cpu_sample(procs: &mut [ProcInfo], sampler: &mut CpuSampler) {
    let Some(curr_total) = read_linux_total_cpu_ticks() else {
        return;
    };
    let mut curr_proc_map = HashMap::with_capacity(procs.len());
    for p in procs.iter() {
        if let Some(ticks) = read_linux_proc_cpu_ticks(p.pid) {
            curr_proc_map.insert(p.pid, ticks);
        }
    }

    if let Some(prev_total) = sampler.prev_total_ticks {
        let delta_total = curr_total.saturating_sub(prev_total);
        if delta_total > 0 {
            for p in procs.iter_mut() {
                if let (Some(&curr), Some(&prev)) =
                    (curr_proc_map.get(&p.pid), sampler.prev_proc_ticks.get(&p.pid))
                {
                    let delta_proc = curr.saturating_sub(prev);
                    p.cpu_pct = ((delta_proc as f64 / delta_total as f64) * 100.0).clamp(0.0, 100.0);
                } else {
                    p.cpu_pct = 0.0;
                }
            }
        }
    }

    sampler.prev_total_ticks = Some(curr_total);
    sampler.prev_proc_ticks = curr_proc_map;
}

#[cfg(target_os = "linux")]
fn read_linux_total_cpu_ticks() -> Option<u64> {
    let content = fs::read_to_string("/proc/stat").ok()?;
    let first = content.lines().next()?;
    let rest = first.strip_prefix("cpu ")?;
    let total: u64 = rest
        .split_whitespace()
        .filter_map(|s| s.parse::<u64>().ok())
        .sum();
    Some(total)
}

#[cfg(target_os = "linux")]
fn read_linux_proc_cpu_ticks(pid: u32) -> Option<u64> {
    let content = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close_paren = content.rfind(')')?;
    let after = content.get(close_paren + 2..)?;
    let fields: Vec<&str> = after.split_whitespace().collect();
    // Sau `)`: field[0]=state (col 3), ..., field[11]=utime (col 14), field[12]=stime (col 15).
    let utime = fields.get(11)?.parse::<u64>().ok()?;
    let stime = fields.get(12)?.parse::<u64>().ok()?;
    Some(utime.saturating_add(stime))
}

#[cfg(windows)]
fn apply_live_cpu_sample(procs: &mut [ProcInfo], sampler: &mut CpuSampler) {
    let now = Instant::now();
    let cores = logical_cpu_count();
    let mut curr_secs = HashMap::with_capacity(procs.len());
    for p in procs.iter() {
        curr_secs.insert(p.pid, p.cpu_pct);
    }

    if let Some(prev_time) = sampler.prev_instant {
        let elapsed = now.duration_since(prev_time).as_secs_f64();
        if elapsed > 0.05 {
            for p in procs.iter_mut() {
                if let (Some(&curr), Some(&prev)) =
                    (curr_secs.get(&p.pid), sampler.prev_cpu_secs.get(&p.pid))
                {
                    let delta = (curr - prev).max(0.0);
                    p.cpu_pct = ((delta / (elapsed * cores)) * 100.0).clamp(0.0, 100.0);
                } else {
                    p.cpu_pct = 0.0;
                }
            }
        }
    } else {
        for p in procs.iter_mut() {
            p.cpu_pct = 0.0;
        }
    }

    sampler.prev_instant = Some(now);
    sampler.prev_cpu_secs = curr_secs;
}

#[cfg(target_os = "macos")]
fn apply_live_cpu_sample(_procs: &mut [ProcInfo], _sampler: &mut CpuSampler) {}

#[cfg(unix)]
pub(crate) fn collect_base_processes() -> Result<Vec<ProcInfo>, String> {
    let args: &[&str] = if cfg!(target_os = "macos") {
        &["-axo", "pid=,pcpu=,rss=,comm=,args="]
    } else {
        &["-eo", "pid=,pcpu=,rss=,comm=,args=", "--no-headers"]
    };
    let out = Command::new("ps")
        .args(args)
        .output()
        .map_err(|err| format!("failed to run ps: {err}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(parse_unix_ps_output(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(any(unix, test))]
fn parse_unix_ps_output(text: &str) -> Vec<ProcInfo> {
    let cores = logical_cpu_count();
    let mut procs = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let (Some(pid_s), Some(cpu_s), Some(rss_s), Some(comm)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(pid) = pid_s.parse::<u32>() else {
            continue;
        };
        // Chuẩn hoá Irix mode của `ps` (100% * N cores) về thang chuẩn 0%–100%.
        let cpu_pct = (cpu_s.parse::<f64>().unwrap_or(0.0) / cores).clamp(0.0, 100.0);
        let ram_bytes = rss_s.parse::<u64>().unwrap_or(0).saturating_mul(1024);
        let raw_name = comm.rsplit('/').next().unwrap_or(comm);
        let cmdline = parts.collect::<Vec<_>>().join(" ");
        let (name, proc_type) = resolve_name_and_type(raw_name, &cmdline);
        procs.push(ProcInfo {
            pid,
            name,
            proc_type,
            cmdline,
            cpu_pct,
            ram_bytes,
            gpu_mem: None,
            ports: Vec::new(),
        });
    }
    procs
}

#[cfg(windows)]
pub(crate) fn collect_base_processes() -> Result<Vec<ProcInfo>, String> {
    let shell = detect_windows_shell();
    let script = r#"
Get-Process | ForEach-Object {
    $cpu = if ($_.CPU) { [math]::Round($_.CPU, 1) } else { 0 }
    $path = try { $_.Path } catch { '' }
    "$($_.Id)|$($_.ProcessName)|$cpu|$($_.WorkingSet64)|$path"
}
"#;
    let out = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|err| format!("failed to list processes via {shell}: {err}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut procs = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() < 4 {
            continue;
        }
        let Ok(pid) = parts[0].parse::<u32>() else {
            continue;
        };
        let path = parts.get(4).copied().unwrap_or("").trim();
        let cmdline = if path.is_empty() {
            parts[1].to_string()
        } else {
            path.to_string()
        };
        let (name, proc_type) = resolve_name_and_type(parts[1], &cmdline);
        procs.push(ProcInfo {
            pid,
            name,
            proc_type,
            cmdline,
            cpu_pct: parts[2].parse::<f64>().unwrap_or(0.0),
            ram_bytes: parts[3].parse::<u64>().unwrap_or(0),
            gpu_mem: None,
            ports: Vec::new(),
        });
    }
    Ok(procs)
}

#[cfg(target_os = "linux")]
pub(crate) fn collect_listening_ports() -> HashMap<u32, Vec<u16>> {
    let Ok(out) = Command::new("ss").args(["-tulpnH"]).output() else {
        return HashMap::new();
    };
    parse_linux_ss_ports(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_ss_ports(text: &str) -> HashMap<u32, Vec<u16>> {
    let mut map: HashMap<u32, Vec<u16>> = HashMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 7 {
            continue;
        }
        let local_addr = parts[4];
        let Some(port_s) = local_addr.rsplit(':').next() else {
            continue;
        };
        let Ok(port) = port_s.parse::<u16>() else {
            continue;
        };
        let rest = parts[6..].join(" ");
        let mut cursor = rest.as_str();
        while let Some(pos) = cursor.find("pid=") {
            let after = &cursor[pos + 4..];
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(pid) = digits.parse::<u32>() {
                let entry = map.entry(pid).or_default();
                if !entry.contains(&port) {
                    entry.push(port);
                }
            }
            cursor = after;
        }
    }
    for ports in map.values_mut() {
        ports.sort_unstable();
    }
    map
}

#[cfg(target_os = "macos")]
pub(crate) fn collect_listening_ports() -> HashMap<u32, Vec<u16>> {
    let Ok(out) = Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pn"])
        .output()
    else {
        return HashMap::new();
    };
    let mut map: HashMap<u32, Vec<u16>> = HashMap::new();
    let mut current_pid: Option<u32> = None;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(pid_s) = line.strip_prefix('p') {
            current_pid = pid_s.parse::<u32>().ok();
        } else if let Some(addr) = line.strip_prefix('n')
            && let Some(pid) = current_pid
            && let Some(port_s) = addr.rsplit(':').next()
            && let Ok(port) = port_s.parse::<u16>()
        {
            let entry = map.entry(pid).or_default();
            if !entry.contains(&port) {
                entry.push(port);
            }
        }
    }
    for ports in map.values_mut() {
        ports.sort_unstable();
    }
    map
}

#[cfg(windows)]
pub(crate) fn collect_listening_ports() -> HashMap<u32, Vec<u16>> {
    let shell = detect_windows_shell();
    let script = r#"
Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | ForEach-Object {
    "$($_.OwningProcess)|$($_.LocalPort)"
}
"#;
    let Ok(out) = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    else {
        return HashMap::new();
    };
    let mut map: HashMap<u32, Vec<u16>> = HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split('|');
        if let (Some(pid_s), Some(port_s)) = (parts.next(), parts.next())
            && let (Ok(pid), Ok(port)) = (pid_s.parse::<u32>(), port_s.parse::<u16>())
        {
            let entry = map.entry(pid).or_default();
            if !entry.contains(&port) {
                entry.push(port);
            }
        }
    }
    for ports in map.values_mut() {
        ports.sort_unstable();
    }
    map
}

pub(crate) fn has_nvidia_smi() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        Command::new("nvidia-smi")
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
    })
}

fn collect_gpu_usage() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    if !has_nvidia_smi() {
        return map;
    }
    let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-compute-apps=pid,used_memory",
            "--format=csv,noheader,nounits",
        ])
        .output()
    else {
        return map;
    };
    if !out.status.success() {
        return map;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split(',');
        if let (Some(pid_s), Some(mem_s)) = (parts.next(), parts.next())
            && let Ok(pid) = pid_s.trim().parse::<u32>()
            && let Ok(mib) = mem_s.trim().parse::<u64>()
        {
            map.insert(pid, format!("{mib} MB"));
        }
    }
    map
}

#[cfg(windows)]
fn detect_windows_shell() -> &'static str {
    static SHELL: OnceLock<&'static str> = OnceLock::new();
    SHELL.get_or_init(|| {
        if Command::new("pwsh").arg("-Version").output().is_ok() {
            "pwsh"
        } else {
            "powershell"
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_ss_listening_ports() {
        let sample = "tcp LISTEN 0 511 127.0.0.1:8080 0.0.0.0:* users:((\"node\",pid=4242,fd=19))\n\
                      tcp LISTEN 0 511 [::]:3000 [::]:* users:((\"node\",pid=4242,fd=20))";
        let map = parse_linux_ss_ports(sample);
        assert_eq!(map.get(&4242), Some(&vec![3000, 8080]));
    }

    #[test]
    fn parses_unix_ps_line() {
        let sample = " 1234  2.5 51200 node /usr/bin/node server.js\n";
        let procs = parse_unix_ps_output(sample);
        assert_eq!(procs.len(), 1);
        assert_eq!(procs[0].pid, 1234);
        assert_eq!(procs[0].name, "node");
        assert_eq!(procs[0].ram_bytes, 51200 * 1024);
    }
}
