use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph, Wrap};

use crate::tui::state::{ArgPrompt, KillConfirm};
use crate::tui::types::CopyMenu;

pub fn draw_help_dialog(f: &mut Frame, area: Rect) {
    let popup = centered_rect(72, 76, area);
    f.render_widget(Clear, popup);

    let lines = vec![
        Line::from(Span::styled(
            "Global Navigation",
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )),
        help_row("1 / 2 / 3 / 4", "Switch tab: Commands | Processes | Disk | Network"),
        help_row("← / → or Tab", "Switch focus between panes"),
        help_row("Ctrl+O", "Copy selected row / active pane text to clipboard"),
        help_row("Ctrl+Y", "Open Copy to clipboard menu (lazygit-style)"),
        help_row("↑ / ↓ or j / k", "Move selection / scroll output"),
        help_row("PgUp / PgDn", "Fast scroll up / down (15 rows)"),
        help_row("Home / End", "Jump to top / bottom of list"),
        help_row("Shift + ?", "Toggle this Help dialog"),
        help_row("q / Ctrl+C", "Quit binx TUI"),
        Line::from(""),
        Line::from(Span::styled(
            "[1] Commands Tab",
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        )),
        help_row("Enter", "Run selected command (opens arg dialog if needed)"),
        help_row("a", "Always open argument dialog with live suggestions"),
        help_row("/", "Filter commands by name, group, or description"),
        Line::from(""),
        Line::from(Span::styled(
            "[2] Processes Tab",
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        )),
        help_row("Ctrl+F / /", "Fuzzy search processes by name, type, or port (accent & space tolerant)"),
        help_row("p", "Toggle listening-ports-only (servers) filter"),
        help_row("s", "Cycle sort order (CPU -> RAM -> PID -> Name)"),
        help_row("f / F", "Freeze / resume 1s realtime refresh"),
        help_row("K (Shift+k)", "Force kill (-9) selected process + all children"),
        help_row("x / Delete", "Kill selected process + all child processes"),
        help_row("r", "Refresh process table"),
        Line::from(""),
        Line::from(Span::styled(
            "[3] Disk & [4] Network Tabs",
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        )),
        help_row("Enter / Backspace", "(Disk) Dive into directory / go to parent"),
        help_row("o", "(Disk) Open selected path in file manager"),
        help_row("a", "(Network) Toggle show all interfaces (Docker, VPN, lo)"),
        help_row("r", "Refresh current view"),
    ];

    let block = Block::default()
        .title(" Help — Keybindings (Esc / ? to close) ")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Cyan));

    let widget = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    f.render_widget(widget, popup);
}

pub fn draw_arg_dialog(f: &mut Frame, area: Rect, prompt: &ArgPrompt) {
    let popup = centered_rect(72, 60, area);
    f.render_widget(Clear, popup);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(6), Constraint::Length(1)])
        .split(popup);

    // 1. Ô nhập tham số (viền xanh lá giống Commit summary của lazygit)
    let input_block = Block::default()
        .title(format!(" Run: {} <args> ", prompt.cmd_name))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Green));
    let input_text = Line::from(vec![
        Span::styled(
            format!("{} ", prompt.cmd_name),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::raw(&prompt.input),
        Span::styled("▌", Style::default().fg(Color::Green)),
    ]);
    f.render_widget(Paragraph::new(input_text).block(input_block), chunks[0]);

    // 2. Hộp gợi ý live (cờ + mô tả + đường dẫn từ binx __complete)
    let sugg_block = Block::default()
        .title(format!(
            " Suggestions ({}) — ↑/↓ select, Tab insert ",
            prompt.suggestions.len()
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));

    let items: Vec<ListItem> = if prompt.suggestions.is_empty() {
        vec![ListItem::new(Span::styled(
            "  (no suggestions — type arguments and press Enter)",
            Style::default().fg(Color::DarkGray),
        ))]
    } else {
        let start = prompt.selected_suggestion.saturating_sub(6);
        prompt
            .suggestions
            .iter()
            .enumerate()
            .skip(start)
            .take(12)
            .map(|(idx, cand)| {
                let selected = idx == prompt.selected_suggestion;
                let marker = if selected { "▸ " } else { "  " };
                let style = if selected {
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                };
                let desc_style = if selected {
                    Style::default().fg(Color::Black).bg(Color::Cyan)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{marker}{:<22}", cand.value), style),
                    Span::styled(format!(" {}", cand.desc), desc_style),
                ]))
            })
            .collect()
    };
    f.render_widget(List::new(items).block(sugg_block), chunks[1]);

    // 3. Dòng phím tắt đáy dialog
    let footer = Paragraph::new(Line::from(vec![
        Span::styled("Enter", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
        Span::raw(" Run  "),
        Span::styled("Tab", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::raw(" Insert suggestion  "),
        Span::styled("↑/↓", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::raw(" Pick  "),
        Span::styled("Esc", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
        Span::raw(" Cancel"),
    ]));
    f.render_widget(footer, chunks[2]);
}

pub fn draw_kill_confirm_dialog(f: &mut Frame, area: Rect, target: &KillConfirm) {
    let popup = centered_rect(54, 28, area);
    f.render_widget(Clear, popup);

    let port_line = if target.ports.is_empty() {
        "none".to_string()
    } else {
        target
            .ports
            .iter()
            .map(|p| format!(":{p}"))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let action_label = if target.force_default {
        "FORCE KILL (-9)"
    } else {
        "Kill"
    };
    let title = if target.force_default {
        " Confirm Force Kill (-9) Process Tree "
    } else {
        " Confirm Kill Process Tree "
    };

    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw(format!("  {action_label} process ")),
            Span::styled(
                &target.name,
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(" (PID {})", target.pid)),
        ]),
        Line::from(format!("  and ALL child processes? (Ports: {port_line})")),
        Line::from(""),
        Line::from(vec![
            Span::raw("  "),
            Span::styled("[y / Enter]", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
            Span::raw(if target.force_default {
                " Force kill (-9)   "
            } else {
                " Confirm kill   "
            }),
            Span::styled("[f]", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::raw(" Force (-9)   "),
            Span::styled("[n / Esc]", Style::default().fg(Color::Cyan)),
            Span::raw(" Cancel"),
        ]),
    ];

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Red));

    f.render_widget(Paragraph::new(lines).block(block), popup);
}

pub fn draw_copy_menu_dialog(f: &mut Frame, area: Rect, menu: &CopyMenu) {
    let height = (menu.items.len() as u16 + 2).min(area.height.saturating_sub(4));
    let width = 56u16.min(area.width.saturating_sub(4));
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect::new(x, y, width, height);
    f.render_widget(Clear, popup);

    let counter = format!(
        " {} of {} ",
        (menu.selected + 1).min(menu.items.len()),
        menu.items.len()
    );
    let block = Block::default()
        .title("Copy to clipboard")
        .title_bottom(Line::from(counter).alignment(Alignment::Right))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Green));

    let items: Vec<ListItem> = menu
        .items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let selected = idx == menu.selected;
            let disabled = item.is_disabled();
            let key_str = match item.key {
                Some(ch) => format!(" {ch} "),
                None => "   ".to_string(),
            };

            let (key_style, label_style) = if selected {
                let bg = Style::default().bg(Color::Blue);
                if disabled {
                    (
                        bg.fg(Color::DarkGray),
                        bg.fg(Color::Gray).add_modifier(Modifier::CROSSED_OUT),
                    )
                } else {
                    (
                        bg.fg(Color::Green).add_modifier(Modifier::BOLD),
                        bg.fg(Color::White).add_modifier(Modifier::BOLD),
                    )
                }
            } else if disabled {
                (
                    Style::default().fg(Color::DarkGray),
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::CROSSED_OUT),
                )
            } else {
                (
                    Style::default().fg(Color::Green),
                    Style::default().fg(Color::White),
                )
            };

            let pad = width
                .saturating_sub(2)
                .saturating_sub(3 + item.label.len() as u16) as usize;
            ListItem::new(Line::from(vec![
                Span::styled(key_str, key_style),
                Span::styled(format!("{}{}", item.label, " ".repeat(pad)), label_style),
            ]))
        })
        .collect();

    f.render_widget(List::new(items).block(block), popup);
}

fn help_row<'a>(key: &'a str, desc: &'a str) -> Line<'a> {
    Line::from(vec![
        Span::styled(
            format!("  {key:<20}"),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
        Span::raw(desc),
    ])
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
