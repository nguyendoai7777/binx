use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const COLOR_BLUE_BOLD: &str = "\x1b[1;34m";
const COLOR_RESET: &str = "\x1b[0m";

pub fn cmd_ls(args: &[String], default_long_all: bool) -> ExitCode {
    let mut show_all = default_long_all;
    let mut long_fmt = default_long_all;
    let mut human = default_long_all;
    let mut one_per_line = false;
    let mut targets = Vec::new();

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for ch in arg[1..].chars() {
                match ch {
                    'a' | 'A' => show_all = true,
                    'l' => long_fmt = true,
                    'h' => human = true,
                    '1' => one_per_line = true,
                    _ => {
                        eprintln!("ls: invalid option -- '{ch}'");
                        return ExitCode::from(2);
                    }
                }
            }
        } else {
            targets.push(PathBuf::from(arg));
        }
    }
    if targets.is_empty() {
        targets.push(PathBuf::from("."));
    }

    let multi = targets.len() > 1;
    let mut had_error = false;
    for (idx, target) in targets.iter().enumerate() {
        if multi {
            if idx > 0 {
                println!();
            }
            println!("{}:", target.display());
        }
        if let Err(err) = list_one(target, show_all, long_fmt, human, one_per_line) {
            eprintln!("ls: cannot access '{}': {err}", target.display());
            had_error = true;
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn list_one(
    target: &Path,
    show_all: bool,
    long_fmt: bool,
    human: bool,
    one_per_line: bool,
) -> io::Result<()> {
    let meta = fs::symlink_metadata(target)?;
    if !meta.is_dir() {
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        print_ls_entry(name, &meta, long_fmt, human);
        if !long_fmt {
            println!();
        }
        return Ok(());
    }

    let mut items: Vec<(String, fs::Metadata)> = Vec::new();
    for entry in fs::read_dir(target)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_all && name.starts_with('.') {
            continue;
        }
        let Ok(emeta) = entry.metadata() else {
            continue;
        };
        items.push((name, emeta));
    }
    items.sort_by_key(|a| a.0.to_ascii_lowercase());

    if long_fmt || one_per_line {
        for (name, emeta) in &items {
            print_ls_entry(name, emeta, long_fmt, human);
            if !long_fmt {
                println!();
            }
        }
    } else {
        for (i, (name, emeta)) in items.iter().enumerate() {
            if i > 0 {
                print!("  ");
            }
            print_ls_name(name, emeta);
        }
        if !items.is_empty() {
            println!();
        }
    }
    Ok(())
}

fn print_ls_entry(name: &str, meta: &fs::Metadata, long_fmt: bool, human: bool) {
    if !long_fmt {
        print_ls_name(name, meta);
        return;
    }
    let kind = if meta.is_dir() {
        "d"
    } else if meta.file_type().is_symlink() {
        "l"
    } else {
        "-"
    };
    let ro = if meta.permissions().readonly() {
        "r--"
    } else {
        "rw-"
    };
    let size = if human {
        format_human_size(meta.len())
    } else {
        format!("{:>10}", meta.len())
    };
    let mtime = meta
        .modified()
        .ok()
        .map(format_system_time)
        .unwrap_or_else(|| "---- -- -- --:--".to_string());
    print!("{kind}{ro}  {size:>8}  {mtime}  ");
    print_ls_name(name, meta);
    println!();
}

fn print_ls_name(name: &str, meta: &fs::Metadata) {
    if meta.is_dir() {
        print!("{COLOR_BLUE_BOLD}{name}/{COLOR_RESET}");
    } else {
        print!("{name}");
    }
}

fn format_human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes}B")
    } else {
        format!("{val:.1}{}", UNITS[idx])
    }
}

fn format_system_time(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Tính ngày UTC đơn giản (thuật toán Howard Hinnant) không cần crate ngoài.
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{min:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_human_sizes() {
        assert_eq!(format_human_size(512), "512B");
        assert_eq!(format_human_size(2048), "2.0K");
    }
}
