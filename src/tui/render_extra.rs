use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph, Row, Table, Wrap};

use crate::tui::render::{format_bytes, pane_block, pane_block_with_counter, render_scrollbar};
use crate::tui::state::{AppState, FocusPane};
use crate::unix_ipcfg_sys::prefix_to_netmask;

pub fn draw_disk_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let vol_h = (app.volumes.len() as u16 + 3).clamp(4, 8);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(vol_h), Constraint::Min(8)])
        .split(area);

    // Top pane: ổ đĩa chính
    let vol_focused = app.focus == FocusPane::Right;
    let vol_block = pane_block(" Drives ".to_string(), vol_focused);
    let header = Row::new(["Drive", "Mount", "Used / Total", "Free", "Use%"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let vol_rows: Vec<Row> = app
        .volumes
        .iter()
        .enumerate()
        .map(|(idx, v)| {
            let pct = if v.total == 0 {
                0.0
            } else {
                (v.used as f64 / v.total as f64) * 100.0
            };
            let style = if vol_focused && idx == app.disk_vol_selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            Row::new([
                v.name.clone(),
                v.mount.clone(),
                format!("{} / {}", format_bytes(v.used), format_bytes(v.total)),
                format_bytes(v.avail),
                format!("{pct:.0}%"),
            ])
            .style(style)
        })
        .collect();
    let vol_table = Table::new(
        vol_rows,
        [
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(22),
            Constraint::Length(11),
            Constraint::Min(6),
        ],
    )
    .header(header)
    .block(vol_block);
    f.render_widget(vol_table, rows[0]);

    // Bottom pane: thư mục hiện tại
    let scan_tag = if app.disk_loading { " [Scanning]" } else { "" };
    let dir_title = format!(
        " {} — Total: {} ({} items){} ",
        app.disk_cwd.display(),
        format_bytes(app.disk_total_size),
        app.disk_entries.len(),
        scan_tag,
    );
    let dir_block = pane_block_with_counter(
        dir_title,
        app.focus == FocusPane::Left,
        app.disk_selected,
        app.disk_entries.len(),
    );
    let inner_h = rows[1].height.saturating_sub(2) as usize;
    let start = app.disk_selected.saturating_sub(inner_h.saturating_sub(1));

    let items: Vec<ListItem> = app
        .disk_entries
        .iter()
        .enumerate()
        .skip(start)
        .take(inner_h.max(1))
        .map(|(idx, e)| {
            let pct = if app.disk_total_size == 0 {
                0.0
            } else {
                (e.size as f64 / app.disk_total_size as f64) * 100.0
            };
            let filled = ((pct / 100.0) * 12.0).round() as usize;
            let bar = format!("{}{}", "█".repeat(filled), "░".repeat(12 - filled));
            let suffix = if e.is_dir { "/" } else { "" };
            let style = if idx == app.disk_selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD)
            } else if e.is_dir {
                Style::default().fg(Color::Cyan)
            } else {
                Style::default()
            };
            ListItem::new(Span::styled(
                format!(
                    " {:>9}  {:>4.0}%  {bar}  {}{suffix}",
                    format_bytes(e.size),
                    pct,
                    e.name
                ),
                style,
            ))
        })
        .collect();
    f.render_widget(List::new(items).block(dir_block), rows[1]);
    render_scrollbar(
        f,
        rows[1],
        app.disk_entries.len(),
        app.disk_selected,
        inner_h,
    );
}

pub fn draw_network_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
        .split(area);

    let list = app.visible_interfaces();
    let mode = if app.net_show_all { "All" } else { "Active" };
    let loading_tag = if app.net_loading && !app.net_loaded {
        " [Loading]"
    } else {
        ""
    };
    let left_block = pane_block_with_counter(
        format!(" Interfaces [{mode}] ({}){} ", list.len(), loading_tag),
        app.focus == FocusPane::Left,
        app.net_selected,
        list.len(),
    );
    let inner_h = cols[0].height.saturating_sub(2) as usize;
    let start = app.net_selected.saturating_sub(inner_h.saturating_sub(1));

    let items: Vec<ListItem> = list
        .iter()
        .enumerate()
        .skip(start)
        .take(inner_h.max(1))
        .map(|(idx, iface)| {
            let selected = idx == app.net_selected;
            let ip_preview = iface
                .ipv4
                .first()
                .map(|(ip, _)| ip.as_str())
                .unwrap_or("-");
            let style = if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD)
            } else if iface.is_up() {
                Style::default().fg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            ListItem::new(Span::styled(
                format!(" {:<14} [{}]  {}", iface.name, iface.status, ip_preview),
                style,
            ))
        })
        .collect();
    f.render_widget(List::new(items).block(left_block), cols[0]);
    render_scrollbar(f, cols[0], list.len(), app.net_selected, inner_h);

    let right_block = pane_block(
        " Interface Details ".to_string(),
        app.focus == FocusPane::Right,
    );
    let lines = if let Some(iface) = list.get(app.net_selected) {
        let mut out = Vec::new();
        if let Some((ip, pref)) = iface.ipv4.first() {
            out.push(kv_line("IPv4", &format!("{ip}/{pref}"), Color::Cyan));
            out.push(kv_line("Subnet Mask", &prefix_to_netmask(*pref), Color::White));
        } else {
            out.push(kv_line("IPv4", "-", Color::DarkGray));
        }
        out.push(kv_line(
            "Gateway",
            iface.gateway.as_deref().unwrap_or("-"),
            Color::White,
        ));
        let dns = if iface.dns.is_empty() {
            "-".to_string()
        } else {
            iface.dns.join(", ")
        };
        out.push(kv_line("DNS", &dns, Color::White));
        let v6 = if iface.ipv6.is_empty() {
            "-".to_string()
        } else {
            iface.ipv6.join(", ")
        };
        out.push(kv_line("IPv6", &v6, Color::Cyan));
        if let Some(ref mac) = iface.mac {
            out.push(kv_line("MAC", mac, Color::DarkGray));
        }
        if let Some(mtu) = iface.mtu {
            out.push(kv_line("MTU", &mtu.to_string(), Color::DarkGray));
        }
        if let Some(ref desc) = iface.description {
            out.push(kv_line("Adapter", desc, Color::DarkGray));
        }
        out
    } else if app.net_loading {
        vec![Line::from(" Loading network interfaces")]
    } else {
        vec![Line::from(" No active interfaces (press 'a' to show all).")]
    };
    f.render_widget(
        Paragraph::new(lines)
            .block(right_block)
            .scroll((app.net_detail_scroll, 0))
            .wrap(Wrap { trim: false }),
        cols[1],
    );
}

fn kv_line(key: &str, val: &str, val_color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!(" {:<13} ", key),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(val.to_string(), Style::default().fg(val_color)),
    ])
}
