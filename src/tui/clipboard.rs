use std::io::Write;
use std::process::{Command, Stdio};

use crate::tui::render::format_bytes;
use crate::tui::state::{ActiveTab, AppState, FocusPane};
use crate::tui::types::{CopyItem, CopyMenu};
use crate::unix_ipcfg_sys::prefix_to_netmask;

/// Chép chuỗi vào clipboard hệ thống (Linux: wl-copy / xclip / xsel, macOS: pbcopy, Windows: clip).
/// Dùng `Stdio::null()` cho stdout/stderr để `xclip` / `wl-copy` không bị treo khi fork giữ clipboard.
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        return pipe_to_cmd("pbcopy", &[], text);
    }

    #[cfg(windows)]
    {
        if pipe_to_cmd("clip", &[], text).is_ok() {
            return Ok(());
        }
        return Err("failed to copy via clip".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let candidates: &[(&str, &[&str])] = if has_wayland {
            &[
                ("wl-copy", &[]),
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
            ]
        } else {
            &[
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["--clipboard", "--input"]),
                ("wl-copy", &[]),
            ]
        };

        for &(bin, args) in candidates {
            if pipe_to_cmd(bin, args, text).is_ok() {
                return Ok(());
            }
        }
        Err("no clipboard tool found (install wl-copy, xclip, or xsel)".to_string())
    }
}

fn pipe_to_cmd(bin: &str, args: &[&str], text: &str) -> Result<(), String> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{bin}: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("{bin} write: {e}"))?;
    }

    let status = child.wait().map_err(|e| format!("{bin} wait: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{bin} exited with {status}"))
    }
}

/// Lấy nội dung cả dòng hiện tại để copy nhanh bằng `Ctrl+O`.
pub fn current_row_copy_text(app: &AppState) -> Option<(String, String)> {
    match app.tab {
        ActiveTab::Commands => {
            if app.focus == FocusPane::Right {
                let idx = app.output_scroll as usize;
                let line = app
                    .last_cmd_output
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| app.last_cmd_output.join("\n"));
                Some(("output line".to_string(), line))
            } else {
                let cmd = app.selected_command()?;
                let row = format!("{}  [{}]  {}", cmd.name, cmd.group, cmd.summary);
                Some(("command row".to_string(), row))
            }
        }
        ActiveTab::Processes => {
            let list = app.filtered_processes();
            let p = *list.get(app.proc_selected)?;
            if app.focus == FocusPane::Right {
                let cmd = if p.cmdline.is_empty() {
                    p.name.clone()
                } else {
                    p.cmdline.clone()
                };
                Some(("process cmd".to_string(), cmd))
            } else {
                let ptype = if p.proc_type.is_empty() {
                    "-"
                } else {
                    &p.proc_type
                };
                let ports = format_ports(&p.ports);
                let row = format!(
                    "{} | {} | PID {} | CPU {:.1}% | RAM {} | Port {}",
                    p.name,
                    ptype,
                    p.pid,
                    p.cpu_pct,
                    format_bytes(p.ram_bytes),
                    ports
                );
                Some(("process row".to_string(), row))
            }
        }
        ActiveTab::Disk => {
            if app.focus == FocusPane::Right {
                let v = app.volumes.get(app.disk_vol_selected)?;
                let row = format!(
                    "{}  {}  {} / {}  Free {}",
                    v.name,
                    v.mount,
                    format_bytes(v.used),
                    format_bytes(v.total),
                    format_bytes(v.avail)
                );
                Some(("drive row".to_string(), row))
            } else {
                let e = app.disk_entries.get(app.disk_selected)?;
                let row = format!("{}  {}", format_bytes(e.size), e.path.display());
                Some(("disk row".to_string(), row))
            }
        }
        ActiveTab::Network => {
            let list = app.visible_interfaces();
            let iface = *list.get(app.net_selected)?;
            if app.focus == FocusPane::Right {
                Some(("interface details".to_string(), format_interface_details(iface)))
            } else {
                let ip = iface
                    .ipv4
                    .first()
                    .map(|(ip, pref)| format!("{ip}/{pref}"))
                    .unwrap_or_else(|| "-".to_string());
                let row = format!("{} [{}] {}", iface.name, iface.status, ip);
                Some(("interface row".to_string(), row))
            }
        }
    }
}

/// Xây dựng menu `Copy to clipboard` kiểu lazygit theo tab hiện tại (`Ctrl+Y`).
pub fn build_copy_menu(app: &AppState) -> Option<CopyMenu> {
    let mut items = match app.tab {
        ActiveTab::Processes => {
            let list = app.filtered_processes();
            let p = *list.get(app.proc_selected)?;
            let ports_val = if p.ports.is_empty() {
                None
            } else {
                Some(
                    p.ports
                        .iter()
                        .map(|pt| pt.to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            };
            let cmd_val = if p.cmdline.is_empty() {
                None
            } else {
                Some(p.cmdline.clone())
            };
            let type_val = if p.proc_type.is_empty() {
                None
            } else {
                Some(p.proc_type.clone())
            };
            let full_row = format!(
                "{} | {} | PID {} | CPU {:.1}% | RAM {} | Port {} | {}",
                p.name,
                if p.proc_type.is_empty() { "-" } else { &p.proc_type },
                p.pid,
                p.cpu_pct,
                format_bytes(p.ram_bytes),
                format_ports(&p.ports),
                if p.cmdline.is_empty() { &p.name } else { &p.cmdline },
            );
            vec![
                CopyItem::new(Some('n'), "Process name", Some(p.name.clone())),
                CopyItem::new(Some('t'), "Process type", type_val),
                CopyItem::new(Some('p'), "PID", Some(p.pid.to_string())),
                CopyItem::new(Some('c'), "Full command (Cmd)", cmd_val),
                CopyItem::new(Some('o'), "Listening port(s)", ports_val),
                CopyItem::new(Some('a'), "Full row summary", Some(full_row)),
            ]
        }
        ActiveTab::Commands => {
            let cmd = app.selected_command()?;
            let out_val = if app.last_cmd_output.len() == 1
                && app.last_cmd_output[0] == "(no command output yet)"
            {
                None
            } else {
                Some(app.last_cmd_output.join("\n"))
            };
            vec![
                CopyItem::new(Some('n'), "Command name", Some(cmd.name.to_string())),
                CopyItem::new(Some('s'), "Command summary", Some(cmd.summary.to_string())),
                CopyItem::new(Some('o'), "Last command output", out_val),
            ]
        }
        ActiveTab::Disk => {
            let e = app.disk_entries.get(app.disk_selected)?;
            let full_row = format!("{}  {}", format_bytes(e.size), e.path.display());
            vec![
                CopyItem::new(Some('p'), "Full path", Some(e.path.display().to_string())),
                CopyItem::new(Some('n'), "Entry name", Some(e.name.clone())),
                CopyItem::new(
                    Some('d'),
                    "Current directory",
                    Some(app.disk_cwd.display().to_string()),
                ),
                CopyItem::new(Some('a'), "Full row summary", Some(full_row)),
            ]
        }
        ActiveTab::Network => {
            let list = app.visible_interfaces();
            let iface = *list.get(app.net_selected)?;
            let ipv4 = iface.ipv4.first().map(|(ip, _)| ip.clone());
            let ipv6 = (!iface.ipv6.is_empty()).then(|| iface.ipv6.join(", "));
            let dns = (!iface.dns.is_empty()).then(|| iface.dns.join(", "));
            vec![
                CopyItem::new(Some('i'), "IPv4 address", ipv4),
                CopyItem::new(Some('g'), "Gateway", iface.gateway.clone()),
                CopyItem::new(Some('d'), "DNS servers", dns),
                CopyItem::new(Some('m'), "MAC address", iface.mac.clone()),
                CopyItem::new(Some('6'), "IPv6 address", ipv6),
                CopyItem::new(Some('n'), "Interface name", Some(iface.name.clone())),
                CopyItem::new(
                    Some('a'),
                    "All interface details",
                    Some(format_interface_details(iface)),
                ),
            ]
        }
    };

    items.push(CopyItem::cancel());
    Some(CopyMenu { items, selected: 0 })
}

fn format_ports(ports: &[u16]) -> String {
    if ports.is_empty() {
        "-".to_string()
    } else {
        ports
            .iter()
            .map(|pt| format!(":{pt}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn format_interface_details(iface: &crate::unix_ipcfg_sys::NetInterface) -> String {
    let mut lines = vec![format!("Interface: {} [{}]", iface.name, iface.status)];
    if let Some((ip, pref)) = iface.ipv4.first() {
        lines.push(format!("IPv4: {ip}/{pref}"));
        lines.push(format!("Subnet Mask: {}", prefix_to_netmask(*pref)));
    }
    if let Some(ref gw) = iface.gateway {
        lines.push(format!("Gateway: {gw}"));
    }
    if !iface.dns.is_empty() {
        lines.push(format!("DNS: {}", iface.dns.join(", ")));
    }
    if !iface.ipv6.is_empty() {
        lines.push(format!("IPv6: {}", iface.ipv6.join(", ")));
    }
    if let Some(ref mac) = iface.mac {
        lines.push(format!("MAC: {mac}"));
    }
    lines.join("\n")
}
