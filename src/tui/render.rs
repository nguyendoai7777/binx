use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, List, ListItem, Paragraph, Row, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Table, Wrap,
};

use crate::completions_data::SPECS;
use crate::tui::dialogs::{draw_arg_dialog, draw_help_dialog, draw_kill_confirm_dialog};
use crate::tui::state::{ActiveTab, AppState, FocusPane, Modal};
use crate::unix_ipcfg_sys::prefix_to_netmask;

pub fn draw(f: &mut Frame, app: &AppState) {
    let area = f.area();
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(10), Constraint::Length(1)])
        .split(area);

    match app.tab {
        ActiveTab::Commands => draw_commands_tab(f, root[0], app),
        ActiveTab::Processes => draw_processes_tab(f, root[0], app),
        ActiveTab::Disk => draw_disk_tab(f, root[0], app),
        ActiveTab::Network => draw_network_tab(f, root[0], app),
    }

    draw_app_tab_bar(f, root[1], app);

    match &app.modal {
        Modal::None => {}
        Modal::Help => draw_help_dialog(f, area),
        Modal::ArgInput(prompt) => draw_arg_dialog(f, area, prompt),
        Modal::KillConfirm(target) => draw_kill_confirm_dialog(f, area, target),
    }
}

fn draw_app_tab_bar(f: &mut Frame, area: Rect, app: &AppState) {
    let tabs = [
        (ActiveTab::Commands, "[1] Commands"),
        (ActiveTab::Processes, "[2] Processes"),
        (ActiveTab::Disk, "[3] Disk"),
        (ActiveTab::Network, "[4] Network"),
    ];
    let mut spans = vec![Span::styled(
        " binx ",
        Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )];
    spans.push(Span::raw(" "));
    for (tab, label) in tabs {
        if app.tab == tab {
            spans.push(Span::styled(
                format!(" {label} "),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                format!(" {label} "),
                Style::default().fg(Color::DarkGray),
            ));
        }
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled(
        "| ? Help  q Quit",
        Style::default().fg(Color::DarkGray),
    ));
    if !app.status_msg.is_empty() {
        spans.push(Span::styled(
            format!("  |  {}", app.status_msg),
            Style::default().fg(Color::Cyan),
        ));
    }
    let hint = match app.tab {
        ActiveTab::Commands => "Enter:Run  a:Args+Suggest  /:Filter  PgUp/PgDn:Scroll  Tab:Pane",
        ActiveTab::Processes => "/:Fuzzy  f:Freeze  p:Ports  s:Sort  K:ForceKill  x:Kill  r:Refresh",
        ActiveTab::Disk => "Enter:OpenDir  Backspace:Parent  o:Explorer/Finder  PgUp/PgDn:Scroll  r:Refresh",
        ActiveTab::Network => "a:ToggleAll  PgUp/PgDn:Scroll  r:Refresh",
    };
    spans.push(Span::styled(
        format!("  |  {hint}"),
        Style::default().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_scrollbar(f: &mut Frame, area: Rect, total: usize, pos: usize, visible: usize) {
    if total <= visible || area.height < 4 {
        return;
    }
    let mut state = ScrollbarState::new(total)
        .position(pos)
        .viewport_content_length(visible);
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol("▐")
        .thumb_style(Style::default().fg(Color::Cyan));
    f.render_stateful_widget(
        scrollbar,
        area.inner(Margin {
            vertical: 1,
            horizontal: 0,
        }),
        &mut state,
    );
}

fn pane_block_with_counter(title: String, focused: bool, pos: usize, total: usize) -> Block<'static> {
    let mut block = pane_block(title, focused);
    if total > 0 {
        let counter = format!(" {} of {} ", (pos + 1).min(total), total);
        block = block.title_bottom(Line::from(counter).alignment(Alignment::Right));
    }
    block
}

fn pane_block(title: String, focused: bool) -> Block<'static> {
    let border_color = if focused {
        Color::Green
    } else {
        Color::DarkGray
    };
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
}

fn draw_commands_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(36), Constraint::Percentage(64)])
        .split(area);

    // Left pane: danh sách lệnh + bộ lọc
    let list = app.filtered_commands();
    let title = if app.cmd_filtering {
        format!(" Commands [/{}▌] ({}) ", app.cmd_filter, list.len())
    } else if !app.cmd_filter.is_empty() {
        format!(" Commands [/{}] ({}) ", app.cmd_filter, list.len())
    } else {
        format!(" Commands ({}) ", list.len())
    };
    let left_block = pane_block_with_counter(title, app.focus == FocusPane::Left, app.cmd_selected, list.len());
    let inner_h = cols[0].height.saturating_sub(2) as usize;
    let start = app.cmd_selected.saturating_sub(inner_h.saturating_sub(1));

    let items: Vec<ListItem> = list
        .iter()
        .enumerate()
        .skip(start)
        .take(inner_h.max(1))
        .map(|(idx, cmd)| {
            let selected = idx == app.cmd_selected;
            let style = if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let grp_style = if selected {
                Style::default().fg(Color::Black).bg(Color::Green)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {:<9}", cmd.name), style),
                Span::styled(format!("[{:<6}] ", cmd.group), grp_style),
                Span::styled(cmd.summary, if selected { style } else { Style::default() }),
            ]))
        })
        .collect();
    f.render_widget(List::new(items).block(left_block), cols[0]);
    render_scrollbar(f, cols[0], list.len(), app.cmd_selected, inner_h);

    // Right pane: chia 2 tầng (Chi tiết + Cờ ở trên, Output chạy gần nhất ở dưới)
    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(cols[1]);

    draw_command_detail_pane(f, right_rows[0], app);

    let out_visible = right_rows[1].height.saturating_sub(2) as usize;
    let out_block = pane_block_with_counter(
        format!(" {} ", app.last_cmd_title),
        app.focus == FocusPane::Right,
        app.output_scroll as usize,
        app.last_cmd_output.len(),
    );
    let out_lines: Vec<Line> = app
        .last_cmd_output
        .iter()
        .map(|l| Line::from(l.as_str()))
        .collect();
    let out_widget = Paragraph::new(out_lines)
        .block(out_block)
        .scroll((app.output_scroll, 0))
        .wrap(Wrap { trim: false });
    f.render_widget(out_widget, right_rows[1]);
    render_scrollbar(
        f,
        right_rows[1],
        app.last_cmd_output.len(),
        app.output_scroll as usize,
        out_visible,
    );
}

fn draw_command_detail_pane(f: &mut Frame, area: Rect, app: &AppState) {
    let block = pane_block(" Details & Flags ".to_string(), false);
    let Some(cmd) = app.selected_command() else {
        f.render_widget(Paragraph::new("No command selected.").block(block), area);
        return;
    };

    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                format!(" {} ", cmd.name),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  [{}]", cmd.group), Style::default().fg(Color::Yellow)),
        ]),
        Line::from(format!(" {}", cmd.summary)),
        Line::from(""),
    ];

    if let Some(comp) = SPECS.iter().find(|s| s.name == cmd.name)
        && !comp.flags.is_empty()
    {
        lines.push(Line::from(Span::styled(
            " Flags:",
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        )));
        for fl in comp.flags {
            let mut label = String::new();
            if let Some(s) = fl.short {
                label.push_str(s);
            }
            if let Some(l) = fl.long {
                if !label.is_empty() {
                    label.push_str(", ");
                }
                label.push_str(l);
            }
            lines.push(Line::from(vec![
                Span::styled(format!("   {:<18}", label), Style::default().fg(Color::Cyan)),
                Span::raw(fl.desc),
            ]));
        }
    } else {
        lines.push(Line::from(Span::styled(
            " Press <Enter> to run directly, or <a> to enter custom arguments.",
            Style::default().fg(Color::DarkGray),
        )));
    }

    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_processes_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let rows_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(4),
        ])
        .split(area);

    draw_system_usage_bar(f, rows_layout[0], app);

    let list = app.filtered_processes();
    let filter_tag = if app.proc_filtering {
        format!(" [/{}▌]", app.proc_filter)
    } else if !app.proc_filter.is_empty() {
        format!(" [/{}]", app.proc_filter)
    } else {
        String::new()
    };
    let port_tag = if app.proc_only_ports {
        " [PortsOnly]"
    } else {
        ""
    };
    let live_tag = if app.proc_frozen {
        "[Frozen]"
    } else {
        "[Live 1s]"
    };
    let title = format!(
        " Processes ({}) {live_tag} | Sort: {}{}{} ",
        list.len(),
        app.proc_sort.label(),
        port_tag,
        filter_tag
    );
    let block = pane_block_with_counter(title, true, app.proc_selected, list.len());

    let visible_h = rows_layout[1].height.saturating_sub(3) as usize;
    let start = app.proc_selected.saturating_sub(visible_h.saturating_sub(1));

    let header = Row::new(["Name", "PID", "CPU", "RAM", "GPU", "Port"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));

    let table_rows: Vec<Row> = list
        .iter()
        .enumerate()
        .skip(start)
        .take(visible_h.max(1))
        .map(|(idx, p)| {
            let ports = if p.ports.is_empty() {
                "-".to_string()
            } else {
                p.ports
                    .iter()
                    .map(|pt| format!(":{pt}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let style = if idx == app.proc_selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            Row::new([
                p.name.clone(),
                p.pid.to_string(),
                format!("{:.1}%", p.cpu_pct),
                format_bytes(p.ram_bytes),
                p.gpu_mem.clone().unwrap_or_else(|| "-".to_string()),
                ports,
            ])
            .style(style)
        })
        .collect();

    let table = Table::new(
        table_rows,
        [
            Constraint::Length(22),
            Constraint::Length(9),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(9),
            Constraint::Min(14),
        ],
    )
    .header(header)
    .block(block);
    f.render_widget(table, rows_layout[1]);
    render_scrollbar(f, rows_layout[1], list.len(), app.proc_selected, visible_h);

    // Bottom detail pane
    let detail_block = pane_block(" Selected Process ".to_string(), false);
    let detail_lines = if let Some(p) = list.get(app.proc_selected) {
        vec![
            Line::from(vec![
                Span::styled(" Name: ", Style::default().fg(Color::DarkGray)),
                Span::styled(&p.name, Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(format!("   PID: {}   CPU: {:.1}%   RAM: {}", p.pid, p.cpu_pct, format_bytes(p.ram_bytes))),
            ]),
            Line::from(vec![
                Span::styled(" Cmd : ", Style::default().fg(Color::DarkGray)),
                Span::raw(if p.cmdline.is_empty() { &p.name } else { &p.cmdline }),
            ]),
        ]
    } else {
        vec![Line::from(" No matching process.")]
    };
    f.render_widget(
        Paragraph::new(detail_lines)
            .block(detail_block)
            .wrap(Wrap { trim: true }),
        rows_layout[2],
    );
}

fn draw_system_usage_bar(f: &mut Frame, area: Rect, app: &AppState) {
    let u = &app.sys_usage;
    let ram_pct = if u.ram_total == 0 {
        0.0
    } else {
        (u.ram_used as f64 / u.ram_total as f64) * 100.0
    };
    let bar_w = if area.width >= 120 { 16 } else { 10 };

    let mut spans = Vec::new();
    spans.push(Span::styled(
        " CPU ",
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    ));
    spans.extend(usage_bar_spans(u.cpu_pct, bar_w));
    spans.push(Span::raw(format!(" {:>5.1}%    ", u.cpu_pct)));

    spans.push(Span::styled(
        "RAM ",
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    ));
    spans.extend(usage_bar_spans(ram_pct, bar_w));
    spans.push(Span::raw(format!(
        " {} / {} ({:.0}%)    ",
        format_bytes(u.ram_used),
        format_bytes(u.ram_total),
        ram_pct
    )));

    spans.push(Span::styled(
        "GPU ",
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    ));
    if let Some(gp) = u.gpu_pct {
        spans.extend(usage_bar_spans(gp, bar_w));
        if let (Some(gu), Some(gt)) = (u.gpu_mem_used, u.gpu_mem_total) {
            spans.push(Span::raw(format!(
                " {:>4.0}% ({} / {})",
                gp,
                format_bytes(gu),
                format_bytes(gt)
            )));
        } else {
            spans.push(Span::raw(format!(" {:>4.0}%", gp)));
        }
    } else if let (Some(gu), Some(gt)) = (u.gpu_mem_used, u.gpu_mem_total) {
        let gp = if gt == 0 {
            0.0
        } else {
            (gu as f64 / gt as f64) * 100.0
        };
        spans.extend(usage_bar_spans(gp, bar_w));
        spans.push(Span::raw(format!(
            " {} / {} ({:.0}%)",
            format_bytes(gu),
            format_bytes(gt),
            gp
        )));
    } else {
        spans.push(Span::styled("N/A", Style::default().fg(Color::DarkGray)));
    }

    let block = pane_block(" System Usage ".to_string(), false);
    f.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

fn usage_bar_spans(pct: f64, width: usize) -> [Span<'static>; 2] {
    let clamped = pct.clamp(0.0, 100.0);
    let filled = ((clamped / 100.0) * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    let color = if clamped >= 90.0 {
        Color::Red
    } else if clamped >= 70.0 {
        Color::Yellow
    } else {
        Color::Green
    };
    [
        Span::styled("█".repeat(filled), Style::default().fg(color)),
        Span::styled("░".repeat(empty), Style::default().fg(Color::DarkGray)),
    ]
}

fn draw_disk_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let vol_h = (app.volumes.len() as u16 + 3).clamp(4, 8);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(vol_h), Constraint::Min(8)])
        .split(area);

    // Top pane: ổ đĩa chính
    let vol_block = pane_block(" Drives ".to_string(), false);
    let header = Row::new(["Drive", "Mount", "Used / Total", "Free", "Use%"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    let vol_rows: Vec<Row> = app
        .volumes
        .iter()
        .map(|v| {
            let pct = if v.total == 0 {
                0.0
            } else {
                (v.used as f64 / v.total as f64) * 100.0
            };
            Row::new([
                v.name.clone(),
                v.mount.clone(),
                format!("{} / {}", format_bytes(v.used), format_bytes(v.total)),
                format_bytes(v.avail),
                format!("{pct:.0}%"),
            ])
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
    let dir_title = format!(
        " {} — Total: {} ({} items) ",
        app.disk_cwd.display(),
        format_bytes(app.disk_total_size),
        app.disk_entries.len()
    );
    let dir_block = pane_block_with_counter(
        dir_title,
        true,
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

fn draw_network_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
        .split(area);

    let list = app.visible_interfaces();
    let mode = if app.net_show_all { "All" } else { "Active" };
    let left_block = pane_block_with_counter(
        format!(" Interfaces [{mode}] ({}) ", list.len()),
        true,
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

    let right_block = pane_block(" Interface Details ".to_string(), false);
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
    } else {
        vec![Line::from(" No active interfaces (press 'a' to show all).")]
    };
    f.render_widget(Paragraph::new(lines).block(right_block).wrap(Wrap { trim: false }), cols[1]);
}

fn kv_line(key: &str, val: &str, val_color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {:<13} ", key), Style::default().fg(Color::DarkGray)),
        Span::styled(val.to_string(), Style::default().fg(val_color)),
    ])
}

fn format_bytes(bytes: u64) -> String {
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
