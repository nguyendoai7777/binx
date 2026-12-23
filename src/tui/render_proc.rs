use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Row, Table, Wrap};

use crate::tui::render::{format_bytes, pane_block, pane_block_with_counter, render_scrollbar};
use crate::tui::state::{AppState, FocusPane};

pub fn draw_processes_tab(f: &mut Frame, area: Rect, app: &AppState) {
    let show_search = app.proc_filtering || !app.proc_filter.is_empty();
    let constraints = if show_search {
        vec![
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(4),
        ]
    } else {
        vec![
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(4),
        ]
    };
    let rows_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    draw_system_usage_bar(f, rows_layout[0], app);

    let (table_area, detail_area) = if show_search {
        draw_process_search_bar(f, rows_layout[1], app);
        (rows_layout[2], rows_layout[3])
    } else {
        (rows_layout[1], rows_layout[2])
    };

    draw_process_table(f, table_area, app);
    draw_process_detail(f, detail_area, app);
}

fn draw_process_search_bar(f: &mut Frame, area: Rect, app: &AppState) {
    let (title, border_color) = if app.proc_filtering {
        (
            " Search Processes (Name / Type / Port) — Enter:Done  Esc:Clear  Ctrl+U:Reset  Ctrl+X:ForceKill ",
            Color::Green,
        )
    } else {
        (
            " Search Filter (Name / Type / Port) — Ctrl+Shift+F / Alt+F:Edit ",
            Color::Cyan,
        )
    };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color));

    let mut spans = vec![Span::styled(
        " Search: ",
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    )];
    if app.proc_filter.is_empty() && app.proc_filtering {
        spans.push(Span::styled("▌", Style::default().fg(Color::Green)));
        spans.push(Span::styled(
            " Type app name, type, or port (accent & space tolerant)",
            Style::default().fg(Color::DarkGray),
        ));
    } else {
        spans.push(Span::raw(&app.proc_filter));
        if app.proc_filtering {
            spans.push(Span::styled("▌", Style::default().fg(Color::Green)));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

fn draw_process_table(f: &mut Frame, area: Rect, app: &AppState) {
    let list = app.filtered_processes();
    let port_tag = if app.proc_only_ports {
        " [PortsOnly]"
    } else {
        ""
    };
    let live_tag = if !app.proc_loaded && app.proc_loading {
        "[Loading]"
    } else if app.proc_frozen {
        "[Frozen]"
    } else {
        "[Live 1s]"
    };
    let title = format!(
        " Processes ({}) {live_tag} | Sort: {}{} ",
        list.len(),
        app.proc_sort.label(),
        port_tag,
    );
    let block = pane_block_with_counter(
        title,
        !app.proc_filtering && app.focus == FocusPane::Left,
        app.proc_selected,
        list.len(),
    );

    let visible_h = area.height.saturating_sub(3) as usize;
    let start = app.proc_selected.saturating_sub(visible_h.saturating_sub(1));

    let header = Row::new(["Name", "Type", "PID", "CPU", "RAM", "GPU", "Port"])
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
            let proc_type = if p.proc_type.is_empty() {
                "-".to_string()
            } else {
                p.proc_type.clone()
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
                proc_type,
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
            Constraint::Length(20),
            Constraint::Length(12),
            Constraint::Length(9),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(9),
            Constraint::Min(14),
        ],
    )
    .header(header)
    .block(block);
    f.render_widget(table, area);
    render_scrollbar(f, area, list.len(), app.proc_selected, visible_h);
}

fn draw_process_detail(f: &mut Frame, area: Rect, app: &AppState) {
    let list = app.filtered_processes();
    let detail_block = pane_block(
        " Selected Process ".to_string(),
        !app.proc_filtering && app.focus == FocusPane::Right,
    );
    let detail_lines = if let Some(p) = list.get(app.proc_selected) {
        let type_part = if p.proc_type.is_empty() {
            String::new()
        } else {
            format!("   Type: {}", p.proc_type)
        };
        vec![
            Line::from(vec![
                Span::styled(" Name: ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    &p.name,
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "{type_part}   PID: {}   CPU: {:.1}%   RAM: {}",
                    p.pid,
                    p.cpu_pct,
                    format_bytes(p.ram_bytes)
                )),
            ]),
            Line::from(vec![
                Span::styled(" Cmd : ", Style::default().fg(Color::DarkGray)),
                Span::raw(if p.cmdline.is_empty() {
                    &p.name
                } else {
                    &p.cmdline
                }),
            ]),
        ]
    } else if !app.proc_loaded && app.proc_loading {
        vec![Line::from(" Loading processes")]
    } else {
        vec![Line::from(" No matching process.")]
    };
    f.render_widget(
        Paragraph::new(detail_lines)
            .block(detail_block)
            .scroll((app.proc_detail_scroll, 0))
            .wrap(Wrap { trim: true }),
        area,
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
