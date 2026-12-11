use std::io::{self, IsTerminal};
use std::process::ExitCode;

use crate::unix_ipcfg_sys::{NetInterface, collect_interfaces, prefix_to_netmask};

const COLOR_BOLD: &str = "\x1b[1m";
const COLOR_CYAN: &str = "\x1b[36m";
const COLOR_GREEN: &str = "\x1b[32m";
const COLOR_DIM: &str = "\x1b[2m";
const COLOR_YELLOW: &str = "\x1b[33m";
const COLOR_RESET: &str = "\x1b[0m";

pub fn cmd_ipcfg(args: &[String]) -> ExitCode {
    let mut show_all = false;
    let mut only_v4 = false;
    let mut only_v6 = false;
    let mut color = io::stdout().is_terminal();

    for arg in args {
        match arg.as_str() {
            "-a" | "--all" => show_all = true,
            "-4" | "--ipv4" => only_v4 = true,
            "-6" | "--ipv6" => only_v6 = true,
            "--no-color" => color = false,
            "-h" | "--help" => {
                print_ipcfg_help();
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("ipcfg: unknown option '{other}'. Run 'ipcfg --help'.");
                return ExitCode::from(2);
            }
        }
    }

    let mut ifaces = match collect_interfaces() {
        Ok(list) => list,
        Err(err) => {
            eprintln!("ipcfg: {err}");
            return ExitCode::from(1);
        }
    };

    // Luôn ưu tiên đưa các card mạng chính (UP, có IPv4/IPv6, không ảo/loopback) lên đầu!
    ifaces.sort_by_key(|iface| {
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

    if only_v4 {
        for iface in &ifaces {
            if iface.is_primary()
                && let Some((ip, _)) = iface.ipv4.first()
            {
                println!("{ip}");
                return ExitCode::SUCCESS;
            }
        }
        eprintln!("ipcfg: no active IPv4 address found");
        return ExitCode::from(1);
    }

    if only_v6 {
        for iface in &ifaces {
            if iface.is_primary()
                && let Some(ip) = pick_preferred_ipv6(&iface.ipv6)
            {
                println!("{ip}");
                return ExitCode::SUCCESS;
            }
        }
        eprintln!("ipcfg: no active IPv6 address found");
        return ExitCode::from(1);
    }

    let selected: Vec<&NetInterface> = if show_all {
        ifaces.iter().collect()
    } else {
        let primary: Vec<&NetInterface> = ifaces.iter().filter(|i| i.is_primary()).collect();
        if primary.is_empty() {
            ifaces
                .iter()
                .filter(|i| i.is_up() && (!i.ipv4.is_empty() || !i.ipv6.is_empty()))
                .collect()
        } else {
            primary
        }
    };

    if selected.is_empty() {
        println!("No active network interfaces found (try 'ipcfg -a').");
        return ExitCode::SUCCESS;
    }

    for (idx, iface) in selected.iter().enumerate() {
        if idx > 0 {
            println!();
        }
        print_interface_card(iface, show_all, color);
    }

    ExitCode::SUCCESS
}

fn print_ipcfg_help() {
    println!(
        "Usage:\n  \
           ipcfg              Show clean summary of active network interfaces (IPv4, Subnet, Gateway, DNS, IPv6)\n  \
           ipcfg -a           Show all system interfaces & full details (most-used fields first)\n  \
           ipcfg -4           Print primary IPv4 address only\n  \
           ipcfg -6           Print primary IPv6 address only\n\n\
         Options:\n  \
           -a, --all          Include all interfaces (Docker, VPN, loopback, DOWN) & MAC/MTU details\n  \
           -4, --ipv4         Print primary IPv4 address on one line\n  \
           -6, --ipv6         Print primary IPv6 address on one line\n  \
           --no-color         Disable ANSI colors"
    );
}

fn print_interface_card(iface: &NetInterface, detailed: bool, color: bool) {
    // Luôn đặt các trường hay dùng nhất lên đầu: IPv4, Subnet Mask, Gateway, DNS, IPv6.
    let mut rows: Vec<(&str, String)> = Vec::new();

    if let Some((ip, prefix)) = iface.ipv4.first() {
        let v4_val = if detailed {
            format!("{ip}/{prefix}")
        } else {
            ip.clone()
        };
        rows.push(("IPv4", v4_val));
        rows.push(("Subnet Mask", prefix_to_netmask(*prefix)));
    } else if detailed {
        rows.push(("IPv4", "-".to_string()));
    }

    if let Some(ref gw) = iface.gateway {
        rows.push(("Gateway", gw.clone()));
    } else if detailed {
        rows.push(("Gateway", "-".to_string()));
    }

    if !iface.dns.is_empty() {
        rows.push(("DNS", iface.dns.join(", ")));
    } else if detailed {
        rows.push(("DNS", "-".to_string()));
    }

    if detailed {
        if iface.ipv6.is_empty() {
            rows.push(("IPv6", "-".to_string()));
        } else {
            rows.push(("IPv6", iface.ipv6.join(", ")));
        }
        if iface.ipv4.len() > 1 {
            let extras: Vec<String> = iface.ipv4[1..]
                .iter()
                .map(|(ip, pref)| format!("{ip}/{pref}"))
                .collect();
            rows.push(("Extra IPv4", extras.join(", ")));
        }
        if let Some(ref mac) = iface.mac {
            rows.push(("MAC", mac.clone()));
        }
        if let Some(mtu) = iface.mtu {
            rows.push(("MTU", mtu.to_string()));
        }
        if let Some(ref desc) = iface.description {
            rows.push(("Adapter", desc.clone()));
        }
        let kind = if iface.is_loopback {
            "Loopback"
        } else if iface.is_virtual {
            "Virtual"
        } else {
            "Physical"
        };
        rows.push(("Type", kind.to_string()));
    } else if let Some(v6) = pick_preferred_ipv6(&iface.ipv6) {
        rows.push(("IPv6", v6.to_string()));
    }

    let label_w = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(11)
        .max(11);
    let title = format!("{} [{}]", iface.name, iface.status);
    let val_w = rows
        .iter()
        .map(|(_, v)| v.chars().count())
        .max()
        .unwrap_or(16)
        .max(title.chars().count().saturating_sub(label_w + 3))
        .clamp(18, 64);

    let total_inner = label_w + val_w + 5;
    let (b_start, b_end) = if color {
        (COLOR_DIM, COLOR_RESET)
    } else {
        ("", "")
    };

    // Header viền nét liền bo góc giống lazygit: ╭─ eth0 [UP] ───────╮
    let dash_fill = total_inner.saturating_sub(title.chars().count() + 3);
    let dashes = "─".repeat(dash_fill);
    if color {
        let status_col = if iface.is_up() {
            COLOR_GREEN
        } else {
            COLOR_YELLOW
        };
        println!(
            "{b_start}╭─ {b_end}{COLOR_BOLD}{}{COLOR_RESET} {status_col}[{}]{COLOR_RESET} {b_start}{dashes}╮{b_end}",
            iface.name, iface.status
        );
    } else {
        println!("╭─ {title} {dashes}╮");
    }

    for (key, val) in &rows {
        let display_val = truncate_chars(val, val_w);
        if color {
            let val_col = if *key == "IPv4" || *key == "IPv6" {
                COLOR_CYAN
            } else {
                ""
            };
            let val_end = if val_col.is_empty() { "" } else { COLOR_RESET };
            println!(
                "{b_start}│{b_end} {COLOR_DIM}{:<label_w$}{COLOR_RESET}   {val_col}{:<val_w$}{val_end} {b_start}│{b_end}",
                key, display_val
            );
        } else {
            println!("│ {:<label_w$}   {:<val_w$} │", key, display_val);
        }
    }

    println!("{b_start}╰{}╯{b_end}", "─".repeat(total_inner));
}

fn pick_preferred_ipv6(addrs: &[String]) -> Option<&str> {
    // Ưu tiên địa chỉ IPv6 global (không phải fe80:: link-local); nếu chỉ có fe80:: thì vẫn hiện.
    addrs
        .iter()
        .find(|ip| !ip.to_ascii_lowercase().starts_with("fe80:"))
        .or_else(|| addrs.first())
        .map(String::as_str)
}

fn truncate_chars(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        return s.to_string();
    }
    let prefix: String = s.chars().take(max_len.saturating_sub(1)).collect();
    format!("{prefix}…")
}
