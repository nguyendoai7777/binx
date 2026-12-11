use std::cmp::Reverse;
use std::io::{self, IsTerminal};
use std::process::ExitCode;

use crate::unix_proc::{ProcInfo, collect_processes};

const COLOR_BOLD: &str = "\x1b[1m";
const COLOR_CYAN: &str = "\x1b[36m";
const COLOR_GREEN: &str = "\x1b[32m";
const COLOR_YELLOW: &str = "\x1b[33m";
const COLOR_RED: &str = "\x1b[31m";
const COLOR_DIM: &str = "\x1b[2m";
const COLOR_RESET: &str = "\x1b[0m";

#[derive(Clone, Copy)]
enum SortBy {
    Auto,
    Cpu,
    Ram,
    Pid,
    Name,
}

pub fn cmd_pfind(args: &[String]) -> ExitCode {
    let mut queries: Vec<String> = Vec::new();
    let mut filter_ports: Vec<u16> = Vec::new();
    let mut only_ports = false;
    let mut show_all = false;
    let mut top: Option<usize> = None;
    let mut sort_by = SortBy::Auto;
    let mut color = io::stdout().is_terminal();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--port" => {
                i += 1;
                let mut found_any = false;
                while i < args.len() && !args[i].starts_with('-') {
                    match parse_port_tokens(&args[i]) {
                        Ok(ports) if !ports.is_empty() => {
                            filter_ports.extend(ports);
                            found_any = true;
                            i += 1;
                        }
                        Ok(_) => {
                            i += 1;
                        }
                        Err(bad) => {
                            if found_any {
                                break;
                            }
                            eprintln!("pfind: invalid port '{bad}'");
                            return ExitCode::from(2);
                        }
                    }
                }
                if !found_any {
                    eprintln!("pfind: option '-p' requires at least one port number");
                    return ExitCode::from(2);
                }
            }
            "-P" | "--ports" => {
                only_ports = true;
                i += 1;
            }
            "-a" | "--all" => {
                show_all = true;
                i += 1;
            }
            "-t" | "--top" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pfind: option '{}' requires a number", args[i]);
                    return ExitCode::from(2);
                };
                match val.parse::<usize>() {
                    Ok(n) => top = Some(n),
                    Err(_) => {
                        eprintln!("pfind: invalid number '{val}'");
                        return ExitCode::from(2);
                    }
                }
                i += 2;
            }
            "-s" | "--sort" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pfind: option '{}' requires cpu|ram|pid|name", args[i]);
                    return ExitCode::from(2);
                };
                sort_by = match val.to_ascii_lowercase().as_str() {
                    "cpu" => SortBy::Cpu,
                    "ram" | "mem" => SortBy::Ram,
                    "pid" => SortBy::Pid,
                    "name" => SortBy::Name,
                    other => {
                        eprintln!("pfind: unknown sort key '{other}' (expected cpu|ram|pid|name)");
                        return ExitCode::from(2);
                    }
                };
                i += 2;
            }
            "--no-color" => {
                color = false;
                i += 1;
            }
            "-h" | "--help" => {
                print_pfind_help();
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("pfind: unknown option '{other}'. Run 'pfind --help'.");
                return ExitCode::from(2);
            }
            text => {
                queries.extend(split_comma_items(text));
                i += 1;
            }
        }
    }

    let procs = match collect_processes() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("pfind: {err}");
            return ExitCode::from(1);
        }
    };

    let self_pid = std::process::id();
    let has_queries = !queries.is_empty();
    let has_ports = !filter_ports.is_empty();
    let mut scored: Vec<(i32, ProcInfo)> = Vec::new();
    for p in procs {
        if p.pid == self_pid {
            continue;
        }
        if has_ports && !p.ports.iter().any(|port| filter_ports.contains(port)) {
            continue;
        }
        if only_ports && p.ports.is_empty() {
            continue;
        }
        if has_queries {
            let best = queries
                .iter()
                .filter_map(|q| {
                    let name_score = fuzzy_score(q, &p.name);
                    let cmd_score = fuzzy_score(q, &p.cmdline).map(|s| s - 30);
                    match (name_score, cmd_score) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (Some(a), None) => Some(a),
                        (None, Some(b)) => Some(b),
                        (None, None) => None,
                    }
                })
                .max();
            let Some(score) = best else {
                continue;
            };
            scored.push((score, p));
        } else {
            scored.push((0, p));
        }
    }

    sort_results(&mut scored, sort_by, has_queries);

    let limit = if let Some(n) = top {
        n
    } else if show_all || has_queries || has_ports || only_ports {
        scored.len()
    } else {
        30
    };

    if scored.is_empty() {
        println!("No matching processes found.");
        return ExitCode::SUCCESS;
    }

    let total_matched = scored.len();
    let shown = total_matched.min(limit);
    print_process_table(&scored[..shown], color);
    if total_matched > shown {
        if color {
            println!(
                "{COLOR_DIM}Showing {shown} of {total_matched} processes (use -a for all or -t <N>){COLOR_RESET}"
            );
        } else {
            println!("Showing {shown} of {total_matched} processes (use -a for all or -t <N>)");
        }
    }
    ExitCode::SUCCESS
}

fn print_pfind_help() {
    println!(
        "Usage:\n  \
           pfind [query...] [-p port...] [-P] [-s cpu|ram|pid|name] [-t N] [-a]\n\n\
         Examples:\n  \
           pfind -p 4200 4201 8888\n  \
           pfind -p 4200,4201,8888\n  \
           pfind node chrome\n  \
           pfind \"Node, vs code, coc coc\"\n\n\
         Options:\n  \
           query            One or more fuzzy queries (space- or comma-separated)\n  \
           -p, --port <N>   Filter by one or more listening ports (space- or comma-separated)\n  \
           -P, --ports      Only show processes with open listening ports\n  \
           -s, --sort <K>   Sort by cpu, ram, pid, or name\n  \
           -t, --top <N>    Limit output rows (default: 30 when no query)\n  \
           -a, --all        Show all processes\n  \
           --no-color       Disable ANSI colors"
    );
}

pub(crate) fn split_comma_items(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub(crate) fn parse_port_tokens(raw: &str) -> Result<Vec<u16>, String> {
    let mut ports = Vec::new();
    for part in raw.split([',', ' ', '\t']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let port = trimmed
            .parse::<u16>()
            .map_err(|_| trimmed.to_string())?;
        ports.push(port);
    }
    Ok(ports)
}

fn sort_results(items: &mut [(i32, ProcInfo)], sort_by: SortBy, has_query: bool) {
    match sort_by {
        SortBy::Auto if has_query => {
            items.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.ram_bytes.cmp(&a.1.ram_bytes))
            });
        }
        SortBy::Auto | SortBy::Cpu => {
            items.sort_by(|a, b| {
                b.1.cpu_pct
                    .total_cmp(&a.1.cpu_pct)
                    .then_with(|| b.1.ram_bytes.cmp(&a.1.ram_bytes))
            });
        }
        SortBy::Ram => items.sort_by_key(|a| Reverse(a.1.ram_bytes)),
        SortBy::Pid => items.sort_by_key(|a| a.1.pid),
        SortBy::Name => items.sort_by_key(|a| a.1.name.to_ascii_lowercase()),
    }
}

fn print_process_table(rows: &[(i32, ProcInfo)], color: bool) {
    let name_w = rows
        .iter()
        .map(|(_, p)| p.name.chars().count())
        .max()
        .unwrap_or(10)
        .clamp(10, 26);

    let port_strs: Vec<String> = rows
        .iter()
        .map(|(_, p)| {
            if p.ports.is_empty() {
                "-".to_string()
            } else {
                p.ports
                    .iter()
                    .map(|port| format!(":{port}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        })
        .collect();
    let port_w = port_strs
        .iter()
        .map(|s| s.chars().count())
        .max()
        .unwrap_or(4)
        .clamp(6, 32);

    let widths = [name_w, 7, 6, 9, 8, port_w];
    let top = draw_border('╭', '┬', '╮', &widths);
    let mid = draw_border('├', '┼', '┤', &widths);
    let bot = draw_border('╰', '┴', '╯', &widths);

    let (b_start, b_end) = if color {
        (COLOR_DIM, COLOR_RESET)
    } else {
        ("", "")
    };
    let bar = format!("{b_start}│{b_end}");

    println!("{b_start}{top}{b_end}");
    if color {
        println!(
            "{bar} {COLOR_BOLD}{:<name_w$}{COLOR_RESET} {bar} {COLOR_BOLD}{:>7}{COLOR_RESET} {bar} {COLOR_BOLD}{:>6}{COLOR_RESET} {bar} {COLOR_BOLD}{:>9}{COLOR_RESET} {bar} {COLOR_BOLD}{:>8}{COLOR_RESET} {bar} {COLOR_BOLD}{:<port_w$}{COLOR_RESET} {bar}",
            "Name", "PID", "CPU", "RAM", "GPU", "Port"
        );
    } else {
        println!(
            "{bar} {:<name_w$} {bar} {:>7} {bar} {:>6} {bar} {:>9} {bar} {:>8} {bar} {:<port_w$} {bar}",
            "Name", "PID", "CPU", "RAM", "GPU", "Port"
        );
    }
    println!("{b_start}{mid}{b_end}");

    for ((_, p), ports_raw) in rows.iter().zip(port_strs.iter()) {
        let name = truncate_chars(&p.name, name_w);
        let cpu_raw = format!("{:.1}%", p.cpu_pct);
        let ram = format_ram(p.ram_bytes);
        let gpu = p.gpu_mem.as_deref().unwrap_or("-");
        let ports = truncate_chars(ports_raw, port_w);

        if color {
            let cpu_col = if p.cpu_pct >= 50.0 {
                COLOR_RED
            } else if p.cpu_pct >= 15.0 {
                COLOR_YELLOW
            } else {
                COLOR_GREEN
            };
            let port_col = if p.ports.is_empty() {
                COLOR_DIM
            } else {
                COLOR_CYAN
            };
            println!(
                "{bar} {:<name_w$} {bar} {:>7} {bar} {cpu_col}{:>6}{COLOR_RESET} {bar} {:>9} {bar} {:>8} {bar} {port_col}{:<port_w$}{COLOR_RESET} {bar}",
                name, p.pid, cpu_raw, ram, gpu, ports
            );
        } else {
            println!(
                "{bar} {:<name_w$} {bar} {:>7} {bar} {:>6} {bar} {:>9} {bar} {:>8} {bar} {:<port_w$} {bar}",
                name, p.pid, cpu_raw, ram, gpu, ports
            );
        }
    }
    println!("{b_start}{bot}{b_end}");
}

fn draw_border(left: char, sep: char, right: char, widths: &[usize]) -> String {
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

/// Fuzzy search (case-insensitive): ưu tiên khớp chính xác > tiền tố > chứa chuỗi > subsequence liền kề.
/// Hỗ trợ truy vấn có khoảng trắng (vd `"vs code"`, `"coc coc"` khớp cả `"vscode"`, `"coccoc"`).
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_ascii_lowercase();
    let direct = fuzzy_score_raw(&q, &c);
    if q.contains(' ') {
        let q_compact: String = q.chars().filter(|ch| !ch.is_whitespace()).collect();
        let c_compact: String = c
            .chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '-' && *ch != '_')
            .collect();
        let compact = fuzzy_score_raw(&q_compact, &c_compact).map(|s| s - 10);
        return match (direct, compact) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
    }
    direct
}

fn fuzzy_score_raw(q: &str, c: &str) -> Option<i32> {
    if c == q {
        return Some(1000);
    }
    if c.starts_with(q) {
        return Some(800 - (c.len() as i32 - q.len() as i32).min(200));
    }
    if let Some(pos) = c.find(q) {
        return Some(600 - (pos as i32).min(200));
    }

    // Fuzzy subsequence matching: mọi ký tự của `q` xuất hiện theo thứ tự trong `c`.
    let mut score = 300i32;
    let mut c_chars = c.char_indices().peekable();
    let mut prev_pos: Option<usize> = None;

    for qc in q.chars() {
        let mut found = None;
        for (idx, cc) in c_chars.by_ref() {
            if cc == qc {
                found = Some(idx);
                break;
            }
        }
        let pos = found?;
        if let Some(prev) = prev_pos {
            if pos == prev + 1 {
                score += 15; // Thưởng cho ký tự khớp liền kề
            } else {
                score -= ((pos - prev) as i32).min(15);
            }
        } else if pos == 0 {
            score += 20;
        }
        prev_pos = Some(pos);
    }
    Some(score)
}

fn format_ram(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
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

fn truncate_chars(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        return s.to_string();
    }
    let prefix: String = s.chars().take(max_len.saturating_sub(1)).collect();
    format!("{prefix}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_ranks_exact_prefix_substring_and_subsequence() {
        let exact = fuzzy_score("node", "node").unwrap();
        let prefix = fuzzy_score("node", "node-server").unwrap();
        let substr = fuzzy_score("node", "my-node-app").unwrap();
        let subseq = fuzzy_score("vsd", "vscode").unwrap();
        assert!(exact > prefix);
        assert!(prefix > substr);
        assert!(substr > subseq);
        assert!(fuzzy_score("xyz", "node").is_none());
        assert!(fuzzy_score("vs code", "vscode").is_some());
        assert!(fuzzy_score("coc coc", "coccoc-browser").is_some());
    }

    #[test]
    fn splits_comma_queries_and_ports() {
        assert_eq!(
            split_comma_items("Node, vs code, coc coc"),
            vec!["Node", "vs code", "coc coc"]
        );
        assert_eq!(parse_port_tokens("4200, 4201,8888").unwrap(), vec![4200, 4201, 8888]);
    }
}
