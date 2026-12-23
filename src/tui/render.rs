use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, List, ListItem, Paragraph, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Wrap,
};

use crate::completions_data::SPECS;
use crate::tui::dialogs::{
    draw_arg_dialog, draw_copy_menu_dialog, draw_help_dialog, draw_kill_confirm_dialog,
};
use crate::tui::render_extra::{draw_disk_tab, draw_network_tab};
use crate::tui::render_proc::draw_processes_tab;
use crate::tui::state::{ActiveTab, AppState, FocusPane, Modal};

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
        Modal::CopyMenu(menu) => draw_copy_menu_dialog(f, area, menu),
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
        ActiveTab::Commands => {
            "Enter:Run  a:Args  /:Filter  ←/→:Pane  Ctrl+O:Copy  Ctrl+Y:CopyMenu"
        }
        ActiveTab::Processes => {
            "Ctrl+Shift+F:Search  Ctrl+F:Freeze  Ctrl+X:ForceKill  Ctrl+S:Sort  Ctrl+P:Ports  Ctrl+O:Copy  Ctrl+Y:Menu"
        }
        ActiveTab::Disk => {
            "Enter:OpenDir  Backspace:Parent  ←/→:Pane  Ctrl+O:Copy  Ctrl+Y:CopyMenu  r:Refresh"
        }
        ActiveTab::Network => "a:ToggleAll  ←/→:Pane  Ctrl+O:Copy  Ctrl+Y:CopyMenu  r:Refresh",
    };
    spans.push(Span::styled(
        format!("  |  {hint}"),
        Style::default().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub(crate) fn render_scrollbar(
    f: &mut Frame,
    area: Rect,
    total: usize,
    pos: usize,
    visible: usize,
) {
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

pub(crate) fn pane_block_with_counter(
    title: String,
    focused: bool,
    pos: usize,
    total: usize,
) -> Block<'static> {
    let mut block = pane_block(title, focused);
    if total > 0 {
        let counter = format!(" {} of {} ", (pos + 1).min(total), total);
        block = block.title_bottom(Line::from(counter).alignment(Alignment::Right));
    }
    block
}

pub(crate) fn pane_block(title: String, focused: bool) -> Block<'static> {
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
    let left_block =
        pane_block_with_counter(title, app.focus == FocusPane::Left, app.cmd_selected, list.len());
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

    f.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: false }),
        area,
    );
}

pub(crate) fn format_bytes(bytes: u64) -> String {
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
