use std::process::Command;

#[cfg(target_os = "linux")]
use std::fs;

use crate::unix_proc::has_nvidia_smi;

#[derive(Debug, Clone, Default)]
pub struct SysUsage {
    pub cpu_pct: f64,
    pub ram_used: u64,
    pub ram_total: u64,
    pub gpu_pct: Option<f64>,
    pub gpu_mem_used: Option<u64>,
    pub gpu_mem_total: Option<u64>,
}

#[derive(Default)]
pub struct SysUsageSampler {
    #[cfg(target_os = "linux")]
    prev_total: Option<u64>,
    #[cfg(target_os = "linux")]
    prev_idle: Option<u64>,
}

impl SysUsageSampler {
    pub fn reset(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.prev_total = None;
            self.prev_idle = None;
        }
    }

    pub fn sample(&mut self, fallback_cpu_pct: f64) -> SysUsage {
        let cpu_pct = self.sample_cpu(fallback_cpu_pct);
        let (ram_used, ram_total) = sample_ram();
        let (gpu_pct, gpu_mem_used, gpu_mem_total) = sample_gpu();
        SysUsage {
            cpu_pct,
            ram_used,
            ram_total,
            gpu_pct,
            gpu_mem_used,
            gpu_mem_total,
        }
    }

    #[cfg(target_os = "linux")]
    fn sample_cpu(&mut self, fallback: f64) -> f64 {
        let Some((total, idle)) = read_linux_cpu_times() else {
            return fallback.clamp(0.0, 100.0);
        };
        let pct = if let (Some(pt), Some(pi)) = (self.prev_total, self.prev_idle) {
            let dt = total.saturating_sub(pt);
            let di = idle.saturating_sub(pi);
            if dt > 0 {
                ((dt.saturating_sub(di) as f64 / dt as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            }
        } else {
            fallback.clamp(0.0, 100.0)
        };
        self.prev_total = Some(total);
        self.prev_idle = Some(idle);
        pct
    }

    #[cfg(not(target_os = "linux"))]
    fn sample_cpu(&mut self, fallback: f64) -> f64 {
        fallback.clamp(0.0, 100.0)
    }
}

#[cfg(target_os = "linux")]
fn read_linux_cpu_times() -> Option<(u64, u64)> {
    let content = fs::read_to_string("/proc/stat").ok()?;
    let first = content.lines().next()?;
    let rest = first.strip_prefix("cpu ")?;
    let vals: Vec<u64> = rest
        .split_whitespace()
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    let total: u64 = vals.iter().sum();
    // idle (index 3) + iowait (index 4 nếu có)
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    Some((total, idle))
}

#[cfg(target_os = "linux")]
fn sample_ram() -> (u64, u64) {
    let Ok(content) = fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }
    let total = total_kb.saturating_mul(1024);
    let used = total_kb.saturating_sub(avail_kb).saturating_mul(1024);
    (used, total)
}

#[cfg(target_os = "macos")]
fn sample_ram() -> (u64, u64) {
    let total = Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
        .unwrap_or(0);
    let Ok(out) = Command::new("vm_stat").output() else {
        return (0, total);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let page_size: u64 = 4096;
    let mut active = 0u64;
    let mut wired = 0u64;
    let mut compressed = 0u64;
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let pages = v.trim().trim_end_matches('.').parse::<u64>().unwrap_or(0);
            match k.trim() {
                "Pages active" => active = pages,
                "Pages wired down" => wired = pages,
                "Pages occupied by compressor" => compressed = pages,
                _ => {}
            }
        }
    }
    let used = (active + wired + compressed).saturating_mul(page_size);
    (used.min(total), total)
}

#[cfg(windows)]
fn sample_ram() -> (u64, u64) {
    let shell = if Command::new("pwsh").arg("-Version").output().is_ok() {
        "pwsh"
    } else {
        "powershell"
    };
    let script = "$os = Get-CimInstance Win32_OperatingSystem; \"$($os.TotalVisibleMemorySize)|$($os.FreePhysicalMemory)\"";
    let Ok(out) = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    else {
        return (0, 0);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let Some((t_s, f_s)) = text.trim().split_once('|') else {
        return (0, 0);
    };
    let total_kb = t_s.parse::<u64>().unwrap_or(0);
    let free_kb = f_s.parse::<u64>().unwrap_or(0);
    let total = total_kb.saturating_mul(1024);
    let used = total_kb.saturating_sub(free_kb).saturating_mul(1024);
    (used, total)
}

fn sample_gpu() -> (Option<f64>, Option<u64>, Option<u64>) {
    // 1. NVIDIA GPU (Linux & Windows)
    if has_nvidia_smi()
        && let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=utilization.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        && out.status.success()
        && let Some(first) = String::from_utf8_lossy(&out.stdout).lines().next()
    {
        let parts: Vec<&str> = first.split(',').map(str::trim).collect();
        if parts.len() >= 3 {
            let pct = parts[0].parse::<f64>().ok();
            let used = parts[1]
                .parse::<u64>()
                .ok()
                .map(|m| m.saturating_mul(1024 * 1024));
            let total = parts[2]
                .parse::<u64>()
                .ok()
                .map(|m| m.saturating_mul(1024 * 1024));
            return (pct, used, total);
        }
    }

    // 2. Linux DRM sysfs (AMD / Intel GPU)
    #[cfg(target_os = "linux")]
    if let Ok(rd) = fs::read_dir("/sys/class/drm") {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = entry.path().join("device");
            let busy = fs::read_to_string(dev.join("gpu_busy_percent"))
                .ok()
                .and_then(|s| s.trim().parse::<f64>().ok());
            let vram_used = fs::read_to_string(dev.join("mem_info_vram_used"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok());
            let vram_total = fs::read_to_string(dev.join("mem_info_vram_total"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok());
            if busy.is_some() || vram_total.is_some() {
                return (busy, vram_used, vram_total);
            }
        }
    }

    (None, None, None)
}
