use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::unix_disk_vol::collect_volumes;

const COLOR_GREEN: &str = "\x1b[32m";
const COLOR_YELLOW: &str = "\x1b[33m";
const COLOR_RED: &str = "\x1b[31m";
const COLOR_CYAN: &str = "\x1b[36m";
const COLOR_DIM: &str = "\x1b[2m";
const COLOR_BOLD: &str = "\x1b[1m";
const COLOR_RESET: &str = "\x1b[0m";

#[derive(Default)]
struct CheckOpts {
    top: usize,
    summary_only: bool,
    largest_files: bool,
    color: bool,
}

pub fn cmd_disk(args: &[String]) -> ExitCode {
    let mut mode_all = false;
    let mut mode_check = false;
    let mut all_fs = false;
    let mut check_opts = CheckOpts {
        top: 10,
        summary_only: false,
        largest_files: false,
        color: io::stdout().is_terminal(),
    };
    let mut target_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-a" | "--all" => {
                mode_all = true;
                i += 1;
            }
            "--all-fs" => {
                mode_all = true;
                all_fs = true;
                i += 1;
            }
            "-c" | "--check" => {
                mode_check = true;
                i += 1;
            }
            "-s" | "--summary" => {
                check_opts.summary_only = true;
                i += 1;
            }
            "-l" | "--largest" => {
                mode_check = true;
                check_opts.largest_files = true;
                i += 1;
            }
            "-t" | "--top" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("disk: option '{}' requires a number or 'all'", args[i]);
                    return ExitCode::from(2);
                };
                if val.eq_ignore_ascii_case("all") {
                    check_opts.top = usize::MAX;
                } else {
                    match val.parse::<usize>() {
                        Ok(n) => check_opts.top = n,
                        Err(_) => {
                            eprintln!("disk: invalid value for --top: '{val}' (expected number or 'all')");
                            return ExitCode::from(2);
                        }
                    }
                }
                i += 2;
            }
            "--no-color" => {
                check_opts.color = false;
                i += 1;
            }
            "-h" | "--help" => {
                print_disk_help();
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("disk: unknown option '{other}'. Run 'disk --help'.");
                return ExitCode::from(2);
            }
            path_arg => {
                mode_check = true;
                target_path = Some(PathBuf::from(path_arg));
                i += 1;
            }
        }
    }

    if !mode_all && !mode_check {
        mode_all = true;
    }

    if mode_all {
        let code = run_list_volumes(all_fs, check_opts.color);
        if code != ExitCode::SUCCESS || !mode_check {
            return code;
        }
        println!();
    }

    let path = target_path.unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    run_check_path(&path, &check_opts)
}

fn print_disk_help() {
    println!(
        "Usage:\n  \
           disk [-a] [--all-fs]                 Show main drives / partitions (used / total)\n  \
           disk -c [path] [-t N] [-s] [-l]      Check size of current dir, target dir, or file\n\n\
         Options:\n  \
           -a, --all        List main disks and partitions (default when no args)\n  \
           --all-fs         Include virtual/system filesystems (Linux/macOS)\n  \
           -c, --check      Inspect size of current directory or given path/file\n  \
           -t, --top <N|all> Show top N largest items inside directory (default: 10, 'all' for all)\n  \
           -s, --summary    Only print total size without child breakdown\n  \
           -l, --largest    Find top N largest individual files recursively\n  \
           --no-color       Disable ANSI colors"
    );
}

fn run_list_volumes(all_fs: bool, color: bool) -> ExitCode {
    let volumes = match collect_volumes(all_fs) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("disk: failed to inspect drives: {err}");
            return ExitCode::from(1);
        }
    };
    if volumes.is_empty() {
        println!("No disks found.");
        return ExitCode::SUCCESS;
    }

    let name_w = volumes
        .iter()
        .map(|v| v.name.len())
        .max()
        .unwrap_or(6)
        .clamp(6, 22);
    let mount_w = volumes
        .iter()
        .map(|v| v.mount.len())
        .max()
        .unwrap_or(5)
        .clamp(5, 24);

    let widths = [name_w, mount_w, 19, 9, 5, 18];
    let top = draw_disk_border('╭', '┬', '╮', &widths);
    let mid = draw_disk_border('├', '┼', '┤', &widths);
    let bot = draw_disk_border('╰', '┴', '╯', &widths);
    let (b_start, b_end) = if color {
        (COLOR_DIM, COLOR_RESET)
    } else {
        ("", "")
    };
    let bar_sep = format!("{b_start}│{b_end}");

    println!("{b_start}{top}{b_end}");
    if color {
        println!(
            "{bar_sep} {COLOR_BOLD}{:<name_w$}{COLOR_RESET} {bar_sep} {COLOR_BOLD}{:<mount_w$}{COLOR_RESET} {bar_sep} {COLOR_BOLD}{:>19}{COLOR_RESET} {bar_sep} {COLOR_BOLD}{:>9}{COLOR_RESET} {bar_sep} {COLOR_BOLD}{:>5}{COLOR_RESET} {bar_sep} {COLOR_BOLD}{:<18}{COLOR_RESET} {bar_sep}",
            "Drive", "Mount", "Used / Total", "Free", "Use%", "Usage"
        );
    } else {
        println!(
            "{bar_sep} {:<name_w$} {bar_sep} {:<mount_w$} {bar_sep} {:>19} {bar_sep} {:>9} {bar_sep} {:>5} {bar_sep} {:<18} {bar_sep}",
            "Drive", "Mount", "Used / Total", "Free", "Use%", "Usage"
        );
    }
    println!("{b_start}{mid}{b_end}");

    for vol in &volumes {
        let pct = percent_of(vol.used, vol.total);
        let usage_pair = format!(
            "{} / {}",
            format_size(vol.used),
            format_size(vol.total)
        );
        let free_str = format_size(vol.avail);
        let bar = render_bar(pct, 16, color);
        println!(
            "{bar_sep} {:<name_w$} {bar_sep} {:<mount_w$} {bar_sep} {:>19} {bar_sep} {:>9} {bar_sep} {:>4.0}% {bar_sep} {bar} {bar_sep}",
            truncate_str(&vol.name, name_w),
            truncate_str(&vol.mount, mount_w),
            usage_pair,
            free_str,
            pct
        );
    }
    println!("{b_start}{bot}{b_end}");
    ExitCode::SUCCESS
}

fn draw_disk_border(left: char, sep: char, right: char, widths: &[usize]) -> String {
    let mut out = String::new();
    out.push(left);
    for (idx, &w) in widths.iter().enumerate() {
        if idx > 0 {
            out.push(sep);
        }
        for _ in 0..(w + 2) {
            out.push('─');
        }
    }
    out.push(right);
    out
}

fn run_check_path(path: &Path, opts: &CheckOpts) -> ExitCode {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) => {
            eprintln!("disk: cannot access '{}': {err}", path.display());
            return ExitCode::from(1);
        }
    };

    let display_path = clean_display_path(path);
    if !meta.is_dir() {
        let size = meta.len();
        let kind = if meta.file_type().is_symlink() {
            "symlink"
        } else {
            "file"
        };
        if opts.color {
            println!(
                "{COLOR_BOLD}{}{COLOR_RESET}  ({kind})  {COLOR_CYAN}{display_path}{COLOR_RESET}",
                format_size(size)
            );
        } else {
            println!("{}  ({kind})  {display_path}", format_size(size));
        }
        return ExitCode::SUCCESS;
    }

    if opts.largest_files {
        return run_largest_files(path, &display_path, opts);
    }

    let mut total_size = 0u64;
    let mut total_files = 0u64;
    let mut total_dirs = 0u64;
    let mut direct_entries: Vec<(String, u64, bool)> = Vec::new();

    match fs::read_dir(path) {
        Ok(rd) => {
            for entry in rd.flatten() {
                let child = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(cmeta) = fs::symlink_metadata(&child) else {
                    continue;
                };
                if cmeta.is_dir() && !cmeta.file_type().is_symlink() {
                    if is_virtual_linux_root_dir(&child) {
                        continue;
                    }
                    let (sz, fc, dc) = dir_stats_recursive(&child);
                    total_size += sz;
                    total_files += fc;
                    total_dirs += dc + 1;
                    direct_entries.push((name, sz, true));
                } else {
                    let sz = cmeta.len();
                    total_size += sz;
                    total_files += 1;
                    direct_entries.push((name, sz, false));
                }
            }
        }
        Err(err) => {
            eprintln!("disk: cannot read directory '{}': {err}", path.display());
            return ExitCode::from(1);
        }
    }

    print_dir_summary(&display_path, total_size, total_files, total_dirs, opts.color);
    if opts.summary_only || opts.top == 0 || direct_entries.is_empty() {
        return ExitCode::SUCCESS;
    }

    direct_entries.sort_by_key(|a| std::cmp::Reverse(a.1));
    let shown = direct_entries.len().min(opts.top);
    println!();
    for (name, sz, is_dir) in direct_entries.iter().take(shown) {
        let pct = percent_of(*sz, total_size);
        let bar = render_bar(pct, 12, opts.color);
        let suffix = if *is_dir { "/" } else { "" };
        println!(
            "  {:>9}  {:>4.0}%  {bar}  {name}{suffix}",
            format_size(*sz),
            pct
        );
    }
    if direct_entries.len() > shown {
        let rest_size: u64 = direct_entries[shown..].iter().map(|e| e.1).sum();
        let rest_count = direct_entries.len() - shown;
        if opts.color {
            println!(
                "  {COLOR_DIM}{:>9}         ({rest_count} more item(s) — use -t <N> or -t all){COLOR_RESET}",
                format_size(rest_size)
            );
        } else {
            println!(
                "  {:>9}         ({rest_count} more item(s) — use -t <N> or -t all)",
                format_size(rest_size)
            );
        }
    }
    ExitCode::SUCCESS
}

fn run_largest_files(root: &Path, display_path: &str, opts: &CheckOpts) -> ExitCode {
    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    let mut total_size = 0u64;
    collect_files_recursive(root, &mut files, &mut total_size);
    files.sort_by_key(|a| std::cmp::Reverse(a.1));

    let shown = files.len().min(opts.top.max(1));
    print_dir_summary(display_path, total_size, files.len() as u64, 0, opts.color);
    println!();
    for (p, sz) in files.iter().take(shown) {
        let rel = p.strip_prefix(root).unwrap_or(p);
        let pct = percent_of(*sz, total_size);
        println!("  {:>9}  {:>4.0}%  {}", format_size(*sz), pct, rel.display());
    }
    ExitCode::SUCCESS
}

fn print_dir_summary(path: &str, total_size: u64, files: u64, dirs: u64, color: bool) {
    if color {
        println!(
            "{COLOR_BOLD}{}{COLOR_RESET}  {COLOR_CYAN}{path}{COLOR_RESET}  {COLOR_DIM}({files} files, {dirs} dirs){COLOR_RESET}",
            format_size(total_size)
        );
    } else {
        println!("{}  {path}  ({files} files, {dirs} dirs)", format_size(total_size));
    }
}

fn dir_stats_recursive(dir: &Path) -> (u64, u64, u64) {
    let mut size = 0u64;
    let mut files = 0u64;
    let mut dirs = 0u64;
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0, 0);
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            if is_virtual_linux_root_dir(&p) {
                continue;
            }
            let (sz, fc, dc) = dir_stats_recursive(&p);
            size += sz;
            files += fc;
            dirs += dc + 1;
        } else {
            size += meta.len();
            files += 1;
        }
    }
    (size, files, dirs)
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<(PathBuf, u64)>, total: &mut u64) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            if is_virtual_linux_root_dir(&p) {
                continue;
            }
            collect_files_recursive(&p, out, total);
        } else {
            let sz = meta.len();
            *total += sz;
            out.push((p, sz));
        }
    }
}

fn is_virtual_linux_root_dir(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        matches!(
            path.to_str(),
            Some("/proc" | "/sys" | "/dev" | "/run")
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        false
    }
}

fn percent_of(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        (part as f64 / total as f64) * 100.0
    }
}

fn render_bar(pct: f64, width: usize, color: bool) -> String {
    let clamped = pct.clamp(0.0, 100.0);
    let filled = ((clamped / 100.0) * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    let fill_str = "█".repeat(filled);
    let empty_str = "░".repeat(empty);
    if !color {
        return format!("[{fill_str}{empty_str}]");
    }
    let tone = if clamped >= 90.0 {
        COLOR_RED
    } else if clamped >= 70.0 {
        COLOR_YELLOW
    } else {
        COLOR_GREEN
    };
    format!("[{tone}{fill_str}{COLOR_RESET}{COLOR_DIM}{empty_str}{COLOR_RESET}]")
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else if val >= 100.0 {
        format!("{val:.0} {}", UNITS[idx])
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let take = max_chars.saturating_sub(1);
    let prefix: String = s.chars().take(take).collect();
    format!("{prefix}…")
}

fn clean_display_path(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let s = resolved.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_disk_sizes() {
        assert_eq!(format_size(500), "500 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
