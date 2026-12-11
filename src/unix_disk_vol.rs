#[cfg(any(unix, test))]
use std::collections::HashSet;
use std::process::Command;

#[derive(Debug)]
pub struct DiskVolume {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub used: u64,
    pub avail: u64,
}

#[cfg(target_os = "linux")]
pub fn collect_volumes(all_fs: bool) -> Result<Vec<DiskVolume>, String> {
    let mut cmd = Command::new("df");
    cmd.args(["-PB1"]);
    if !all_fs {
        for fs_type in [
            "tmpfs",
            "devtmpfs",
            "squashfs",
            "overlay",
            "efivarfs",
            "devpts",
            "proc",
            "sysfs",
            "cgroup2",
            "tracefs",
            "fuse.portal",
        ] {
            cmd.args(["-x", fs_type]);
        }
    }
    let out = cmd
        .output()
        .map_err(|err| format!("failed to run df: {err}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(parse_df_output(&String::from_utf8_lossy(&out.stdout), 1, all_fs))
}

#[cfg(target_os = "macos")]
pub fn collect_volumes(all_fs: bool) -> Result<Vec<DiskVolume>, String> {
    let out = Command::new("df")
        .args(["-k"])
        .output()
        .map_err(|err| format!("failed to run df: {err}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut vols = parse_df_output(&String::from_utf8_lossy(&out.stdout), 1024, all_fs);
    if !all_fs {
        vols.retain(|v| v.mount == "/" || v.mount.starts_with("/Volumes/"));
    }
    Ok(vols)
}

#[cfg(windows)]
pub fn collect_volumes(all_fs: bool) -> Result<Vec<DiskVolume>, String> {
    let shell = if Command::new("pwsh").arg("-Version").output().is_ok() {
        "pwsh"
    } else {
        "powershell"
    };
    let script = r#"
[System.IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady } | ForEach-Object {
    $label = if ($_.VolumeLabel) { $_.VolumeLabel } else { $_.DriveType.ToString() }
    "$($_.Name)|$label|$($_.DriveType)|$($_.TotalSize)|$($_.AvailableFreeSpace)"
}
"#;
    let out = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|err| format!("failed to query drives via {shell}: {err}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut vols = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() < 5 {
            continue;
        }
        if !all_fs && parts[2] == "CDRom" {
            continue;
        }
        let total = parts[3].parse::<u64>().unwrap_or(0);
        let avail = parts[4].parse::<u64>().unwrap_or(0);
        vols.push(DiskVolume {
            name: parts[1].to_string(),
            mount: parts[0].to_string(),
            total,
            used: total.saturating_sub(avail),
            avail,
        });
    }
    Ok(vols)
}

#[cfg(any(unix, test))]
fn parse_df_output(text: &str, block_bytes: u64, all_fs: bool) -> Vec<DiskVolume> {
    let mut vols = Vec::new();
    let mut seen_devices = HashSet::new();
    for line in text.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 6 {
            continue;
        }
        let name = parts[0];
        let total = parts[1]
            .parse::<u64>()
            .unwrap_or(0)
            .saturating_mul(block_bytes);
        let used = parts[2]
            .parse::<u64>()
            .unwrap_or(0)
            .saturating_mul(block_bytes);
        let avail = parts[3]
            .parse::<u64>()
            .unwrap_or(0)
            .saturating_mul(block_bytes);
        let mount = parts[5..].join(" ");
        if total == 0 {
            continue;
        }
        if !all_fs {
            if mount.starts_with("/snap/") || mount == "/boot/efi" {
                continue;
            }
            if !seen_devices.insert(name.to_string()) {
                continue;
            }
        }
        vols.push(DiskVolume {
            name: name.to_string(),
            mount,
            total,
            used,
            avail,
        });
    }
    vols
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_df_and_deduplicates_devices() {
        let sample = "\
Filesystem     1B-blocks         Used    Available Capacity Mounted on
/dev/nvme0n1p2 500000000000 250000000000 250000000000 50% /
/dev/nvme0n1p2 500000000000 250000000000 250000000000 50% /var/snap
/dev/sda1      1000000000000 800000000000 200000000000 80% /mnt/data
";
        let vols = parse_df_output(sample, 1, false);
        assert_eq!(vols.len(), 2);
        assert_eq!(vols[0].mount, "/");
        assert_eq!(vols[1].mount, "/mnt/data");
    }
}
