use std::collections::HashMap;
use std::process::{Command, ExitCode};

#[cfg(unix)]
use std::collections::HashSet;

use crate::unix_pfind::{parse_port_tokens, split_comma_items};
use crate::unix_proc::{ProcInfo, collect_base_processes, collect_listening_ports};

pub fn cmd_kill(args: &[String]) -> ExitCode {
    let mut force = false;
    let mut ports: Vec<u16> = Vec::new();
    let mut pids: Vec<u32> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "-p" | "--port" => {
                i += 1;
                let mut found_any = false;
                while i < args.len() && !args[i].starts_with('-') {
                    match parse_port_tokens(&args[i]) {
                        Ok(parsed) if !parsed.is_empty() => {
                            ports.extend(parsed);
                            found_any = true;
                            i += 1;
                        }
                        Ok(_) => i += 1,
                        Err(bad) => {
                            if found_any {
                                break;
                            }
                            eprintln!("pkill: invalid port '{bad}'");
                            return ExitCode::from(2);
                        }
                    }
                }
                if !found_any {
                    eprintln!("pkill: option '-p' requires at least one port number");
                    return ExitCode::from(2);
                }
            }
            "-9" | "-f" | "--force" | "-KILL" | "-SIGKILL" => {
                force = true;
                i += 1;
            }
            "-TERM" | "-SIGTERM" | "-15" => {
                i += 1;
            }
            "-h" | "--help" => {
                print_kill_help();
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("pkill: unknown option '{other}'. Run 'pkill --help'.");
                return ExitCode::from(2);
            }
            raw => {
                for item in split_comma_items(raw) {
                    if let Ok(pid) = item.parse::<u32>() {
                        pids.push(pid);
                    } else {
                        names.push(item);
                    }
                }
                i += 1;
            }
        }
    }

    if ports.is_empty() && pids.is_empty() && names.is_empty() {
        print_kill_help();
        return ExitCode::from(2);
    }

    let mut had_error = false;
    if !ports.is_empty() && kill_by_ports(&ports, force) != ExitCode::SUCCESS {
        had_error = true;
    }
    if !pids.is_empty() && kill_by_pids(&pids, force) != ExitCode::SUCCESS {
        had_error = true;
    }
    if !names.is_empty() && kill_by_names(&names, force) != ExitCode::SUCCESS {
        had_error = true;
    }

    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn print_kill_help() {
    println!(
        "Usage:\n  \
           pkill [-9|-f] <pid|name...>       Kill process(es) + children by PID or name\n  \
           pkill -p <port...> [-9|-f]        Kill process(es) listening on port(s)\n\n\
         Examples:\n  \
           pkill 1234 5678\n  \
           pkill -p 4200 4201 8888\n  \
           pkill -p 4200,4201,8888\n  \
           pkill \"Node, vs code, coc coc\"\n\n\
         Options:\n  \
           -p, --port     Target listening port(s) (space- or comma-separated)\n  \
           -9, -f         Force kill immediately (SIGKILL on Unix / /F on Windows)"
    );
}

fn kill_by_pids(pids: &[u32], force: bool) -> ExitCode {
    let mut had_error = false;
    for &pid in pids {
        match kill_process_tree(pid, force) {
            Ok(killed) => {
                if killed > 1 {
                    println!("Killed PID {pid} and {} child process(es)", killed - 1);
                } else {
                    println!("Killed PID {pid}");
                }
            }
            Err(err) => {
                eprintln!("pkill: failed to kill PID {pid}: {err}");
                had_error = true;
            }
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn kill_by_ports(ports: &[u16], force: bool) -> ExitCode {
    let port_map = collect_listening_ports();
    let procs = collect_base_processes().unwrap_or_default();
    let name_by_pid: HashMap<u32, String> = procs.into_iter().map(|p| (p.pid, p.name)).collect();

    let mut had_error = false;
    for &port in ports {
        let mut pids: Vec<u32> = port_map
            .iter()
            .filter(|(_, ps)| ps.contains(&port))
            .map(|(pid, _)| *pid)
            .collect();
        pids.sort_unstable();
        pids.dedup();

        if pids.is_empty() {
            eprintln!("pkill: no process listening on port {port}");
            had_error = true;
            continue;
        }
        for pid in pids {
            let name = name_by_pid
                .get(&pid)
                .map(String::as_str)
                .unwrap_or("process");
            match kill_process_tree(pid, force) {
                Ok(killed) => {
                    if killed > 1 {
                        println!(
                            "Killed {name} (PID {pid}) on port {port} (+ {} child process(es))",
                            killed - 1
                        );
                    } else {
                        println!("Killed {name} (PID {pid}) on port {port}");
                    }
                }
                Err(err) => {
                    eprintln!("pkill: failed to kill {name} (PID {pid}) on port {port}: {err}");
                    had_error = true;
                }
            }
        }
    }

    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn kill_by_names(names: &[String], force: bool) -> ExitCode {
    let procs = match collect_base_processes() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("pkill: {err}");
            return ExitCode::from(1);
        }
    };
    let self_pid = std::process::id();
    let mut had_error = false;

    for query in names {
        let matched: Vec<&ProcInfo> = procs
            .iter()
            .filter(|p| p.pid != self_pid && name_matches_safe(query, &p.name))
            .collect();
        if matched.is_empty() {
            eprintln!("pkill: no process matching '{query}'");
            had_error = true;
            continue;
        }
        for p in matched {
            match kill_process_tree(p.pid, force) {
                Ok(killed) => {
                    if killed > 1 {
                        println!(
                            "Killed {} (PID {}) (+ {} child process(es))",
                            p.name,
                            p.pid,
                            killed - 1
                        );
                    } else {
                        println!("Killed {} (PID {})", p.name, p.pid);
                    }
                }
                Err(err) => {
                    eprintln!("pkill: failed to kill {} (PID {}): {err}", p.name, p.pid);
                    had_error = true;
                }
            }
        }
    }
    if had_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Khớp an toàn cho `pkill <name>`: so sánh substring không phân biệt hoa thường
/// (và bỏ khoảng trắng / gạch nối để `"vs code"` khớp `"vscode"`, `"coc coc"` khớp `"coccoc"`).
fn name_matches_safe(query: &str, proc_name: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return false;
    }
    let name = proc_name.to_ascii_lowercase();
    if name.contains(&q) {
        return true;
    }
    let q_compact: String = q
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .collect();
    let name_compact: String = name
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .collect();
    !q_compact.is_empty() && name_compact.contains(&q_compact)
}

#[cfg(unix)]
fn kill_process_tree(root_pid: u32, force: bool) -> Result<usize, String> {
    let descendants = collect_unix_descendants(root_pid);
    let mut targets: Vec<u32> = descendants.into_iter().rev().collect();
    targets.push(root_pid);

    let sig = if force { "-KILL" } else { "-TERM" };
    let mut killed = 0usize;
    let mut last_err = None;

    for pid in targets {
        let out = Command::new("/bin/kill")
            .args([sig, &pid.to_string()])
            .output()
            .or_else(|_| Command::new("kill").args([sig, &pid.to_string()]).output());
        match out {
            Ok(res) if res.status.success() => killed += 1,
            Ok(res) => {
                if pid == root_pid {
                    last_err = Some(String::from_utf8_lossy(&res.stderr).trim().to_string());
                }
            }
            Err(err) => {
                if pid == root_pid {
                    last_err = Some(err.to_string());
                }
            }
        }
    }

    if killed == 0 {
        return Err(last_err.unwrap_or_else(|| "no such process or permission denied".to_string()));
    }
    Ok(killed)
}

#[cfg(unix)]
fn collect_unix_descendants(root_pid: u32) -> Vec<u32> {
    let Ok(out) = Command::new("ps").args(["-eo", "pid=,ppid="]).output() else {
        return Vec::new();
    };
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid_s), Some(ppid_s)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(pid), Ok(ppid)) = (pid_s.parse::<u32>(), ppid_s.parse::<u32>()) {
            children_by_parent.entry(ppid).or_default().push(pid);
        }
    }

    let mut result = Vec::new();
    let mut stack = vec![root_pid];
    let mut visited = HashSet::new();
    visited.insert(root_pid);

    while let Some(curr) = stack.pop() {
        if let Some(kids) = children_by_parent.get(&curr) {
            for &kid in kids {
                if visited.insert(kid) {
                    result.push(kid);
                    stack.push(kid);
                }
            }
        }
    }
    result
}

#[cfg(windows)]
fn kill_process_tree(root_pid: u32, force: bool) -> Result<usize, String> {
    let mut cmd = Command::new("taskkill");
    cmd.arg("/T");
    if force {
        cmd.arg("/F");
    }
    let out = cmd
        .args(["/PID", &root_pid.to_string()])
        .output()
        .map_err(|err| format!("failed to run taskkill: {err}"))?;
    if !out.status.success() {
        if !force {
            return kill_process_tree(root_pid, true);
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err
        });
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let count = stdout.lines().filter(|l| l.contains("SUCCESS")).count().max(1);
    Ok(count)
}
