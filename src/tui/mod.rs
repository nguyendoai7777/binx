mod dialogs;
mod render;
mod state;

use std::io;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::exec;
use crate::tui::state::{
    ActiveTab, AppState, ArgPrompt, FocusPane, KillConfirm, Modal, command_needs_args,
};

pub fn run_tui() -> ExitCode {
    if let Err(err) = enable_raw_mode() {
        eprintln!("binx: failed to enter TUI raw mode: {err}");
        return ExitCode::from(1);
    }
    let mut stdout = io::stdout();
    if let Err(err) = execute!(stdout, EnterAlternateScreen) {
        let _ = disable_raw_mode();
        eprintln!("binx: failed to enter alternate screen: {err}");
        return ExitCode::from(1);
    }

    let backend = CrosstermBackend::new(stdout);
    let result = match Terminal::new(backend) {
        Ok(mut terminal) => run_event_loop(&mut terminal),
        Err(err) => Err(err),
    };

    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen);

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("binx: TUI error: {err}");
            ExitCode::from(1)
        }
    }
}

fn run_event_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> io::Result<()> {
    let mut app = AppState::new();
    let mut last_proc_tick = Instant::now();
    let mut prev_tab = app.tab;

    loop {
        // Chỉ đo realtime mỗi 1s khi đang ở tab Processes và không mở modal;
        // chuyển sang tab khác là ngừng đo ngay lập tức.
        if app.tab != prev_tab {
            prev_tab = app.tab;
            if app.tab == ActiveTab::Processes {
                last_proc_tick = Instant::now();
            }
        } else if app.tab == ActiveTab::Processes
            && !app.proc_frozen
            && matches!(app.modal, Modal::None)
            && last_proc_tick.elapsed() >= Duration::from_secs(1)
        {
            app.refresh_processes();
            last_proc_tick = Instant::now();
        }

        terminal.draw(|f| render::draw(f, &app))?;

        if !event::poll(Duration::from_millis(150))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            break;
        }
        if handle_key(&mut app, key) {
            break;
        }
    }
    Ok(())
}

/// Trả về `true` nếu cần thoát TUI.
fn handle_key(app: &mut AppState, key: KeyEvent) -> bool {
    match &mut app.modal {
        Modal::Help => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter) {
                app.modal = Modal::None;
            }
            return false;
        }
        Modal::ArgInput(_) => {
            handle_arg_modal_key(app, key);
            return false;
        }
        Modal::KillConfirm(_) => {
            handle_kill_modal_key(app, key);
            return false;
        }
        Modal::None => {}
    }

    // Chế độ đang gõ ô lọc `/` ở Commands hoặc Processes
    if app.cmd_filtering {
        handle_cmd_filter_key(app, key);
        return false;
    }
    if app.proc_filtering {
        handle_proc_filter_key(app, key);
        return false;
    }

    // Phím toàn cục
    match key.code {
        KeyCode::Char('q') => return true,
        KeyCode::Char('?') => {
            app.modal = Modal::Help;
            return false;
        }
        KeyCode::Char('1') => {
            app.switch_tab(ActiveTab::Commands);
            return false;
        }
        KeyCode::Char('2') => {
            app.switch_tab(ActiveTab::Processes);
            return false;
        }
        KeyCode::Char('3') => {
            app.switch_tab(ActiveTab::Disk);
            return false;
        }
        KeyCode::Char('4') => {
            app.switch_tab(ActiveTab::Network);
            return false;
        }
        KeyCode::Tab => {
            app.focus = match app.focus {
                FocusPane::Left => FocusPane::Right,
                FocusPane::Right => FocusPane::Left,
            };
            return false;
        }
        _ => {}
    }

    match app.tab {
        ActiveTab::Commands => handle_commands_tab_key(app, key),
        ActiveTab::Processes => handle_processes_tab_key(app, key),
        ActiveTab::Disk => handle_disk_tab_key(app, key),
        ActiveTab::Network => handle_network_tab_key(app, key),
    }
    false
}

fn handle_arg_modal_key(app: &mut AppState, key: KeyEvent) {
    let Modal::ArgInput(ref mut prompt) = app.modal else {
        return;
    };
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
        }
        KeyCode::Enter => {
            let cmd = prompt.cmd_name.clone();
            let input = prompt.input.clone();
            app.modal = Modal::None;
            app.execute_binx_command(&cmd, &input);
        }
        KeyCode::Tab => {
            prompt.apply_selected_suggestion();
        }
        KeyCode::Down => {
            if !prompt.suggestions.is_empty() {
                prompt.selected_suggestion =
                    (prompt.selected_suggestion + 1) % prompt.suggestions.len();
            }
        }
        KeyCode::Up => {
            if !prompt.suggestions.is_empty() {
                prompt.selected_suggestion = prompt
                    .selected_suggestion
                    .checked_sub(1)
                    .unwrap_or(prompt.suggestions.len() - 1);
            }
        }
        KeyCode::Backspace => {
            prompt.input.pop();
            prompt.refresh_suggestions();
        }
        KeyCode::Char(c) => {
            prompt.input.push(c);
            prompt.refresh_suggestions();
        }
        _ => {}
    }
}

fn handle_kill_modal_key(app: &mut AppState, key: KeyEvent) {
    let Modal::KillConfirm(ref target) = app.modal else {
        return;
    };
    let pid = target.pid;
    let name = target.name.clone();
    let force_default = target.force_default;
    match key.code {
        KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
            app.modal = Modal::None;
        }
        KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
            app.modal = Modal::None;
            if force_default {
                app.execute_binx_command("pkill", &format!("-9 {pid}"));
                app.status_msg = format!("Force-killed {name} (PID {pid}) + children");
            } else {
                app.execute_binx_command("pkill", &pid.to_string());
                app.status_msg = format!("Killed {name} (PID {pid}) + children");
            }
            app.refresh_processes();
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            app.modal = Modal::None;
            app.execute_binx_command("pkill", &format!("-9 {pid}"));
            app.status_msg = format!("Force-killed {name} (PID {pid}) + children");
            app.refresh_processes();
        }
        _ => {}
    }
}

fn handle_cmd_filter_key(app: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            app.cmd_filter.clear();
            app.cmd_filtering = false;
            app.cmd_selected = 0;
        }
        KeyCode::Enter => {
            app.cmd_filtering = false;
        }
        KeyCode::Backspace => {
            app.cmd_filter.pop();
            app.cmd_selected = 0;
        }
        KeyCode::Char(c) => {
            app.cmd_filter.push(c);
            app.cmd_selected = 0;
        }
        _ => {}
    }
}

fn handle_proc_filter_key(app: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            app.proc_filter.clear();
            app.proc_filtering = false;
            app.proc_selected = 0;
        }
        KeyCode::Enter => {
            app.proc_filtering = false;
        }
        KeyCode::Backspace => {
            app.proc_filter.pop();
            app.proc_selected = 0;
        }
        KeyCode::Char(c) => {
            app.proc_filter.push(c);
            app.proc_selected = 0;
        }
        _ => {}
    }
}

const PAGE_STEP: usize = 15;

fn handle_commands_tab_key(app: &mut AppState, key: KeyEvent) {
    if app.focus == FocusPane::Right {
        let max_scroll = app.last_cmd_output.len().saturating_sub(1) as u16;
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                app.output_scroll = app.output_scroll.saturating_add(1).min(max_scroll);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.output_scroll = app.output_scroll.saturating_sub(1);
            }
            KeyCode::PageDown => {
                app.output_scroll = app
                    .output_scroll
                    .saturating_add(PAGE_STEP as u16)
                    .min(max_scroll);
            }
            KeyCode::PageUp => {
                app.output_scroll = app.output_scroll.saturating_sub(PAGE_STEP as u16);
            }
            KeyCode::Home => app.output_scroll = 0,
            KeyCode::End => app.output_scroll = max_scroll,
            _ => {}
        }
        return;
    }

    let len = app.filtered_commands().len();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.cmd_selected = (app.cmd_selected + 1) % len;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            app.cmd_selected = app.cmd_selected.checked_sub(1).unwrap_or(len - 1);
        }
        KeyCode::PageDown if len > 0 => {
            app.cmd_selected = (app.cmd_selected + PAGE_STEP).min(len - 1);
        }
        KeyCode::PageUp if len > 0 => {
            app.cmd_selected = app.cmd_selected.saturating_sub(PAGE_STEP);
        }
        KeyCode::Home if len > 0 => app.cmd_selected = 0,
        KeyCode::End if len > 0 => app.cmd_selected = len - 1,
        KeyCode::Char('/') => {
            app.cmd_filtering = true;
        }
        KeyCode::Enter => {
            if let Some(cmd) = app.selected_command() {
                if command_needs_args(cmd.name) {
                    app.modal = Modal::ArgInput(ArgPrompt::new(cmd.name));
                } else {
                    app.execute_binx_command(cmd.name, "");
                }
            }
        }
        KeyCode::Char('a') => {
            if let Some(cmd) = app.selected_command() {
                app.modal = Modal::ArgInput(ArgPrompt::new(cmd.name));
            }
        }
        _ => {}
    }
}

fn handle_processes_tab_key(app: &mut AppState, key: KeyEvent) {
    let len = app.filtered_processes().len();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.proc_selected = (app.proc_selected + 1) % len;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            app.proc_selected = app.proc_selected.checked_sub(1).unwrap_or(len - 1);
        }
        KeyCode::PageDown if len > 0 => {
            app.proc_selected = (app.proc_selected + PAGE_STEP).min(len - 1);
        }
        KeyCode::PageUp if len > 0 => {
            app.proc_selected = app.proc_selected.saturating_sub(PAGE_STEP);
        }
        KeyCode::Home if len > 0 => app.proc_selected = 0,
        KeyCode::End if len > 0 => app.proc_selected = len - 1,
        KeyCode::Char('/') => app.proc_filtering = true,
        KeyCode::Char('p') => {
            app.proc_only_ports = !app.proc_only_ports;
            app.proc_selected = 0;
        }
        KeyCode::Char('s') => {
            app.proc_sort = app.proc_sort.next();
            app.proc_selected = 0;
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            app.proc_frozen = !app.proc_frozen;
            if app.proc_frozen {
                app.status_msg = "Frozen (press f to resume live 1s)".to_string();
            } else {
                app.cpu_sampler.reset();
                app.sys_usage_sampler.reset();
                app.refresh_processes();
            }
        }
        KeyCode::Char('r') => app.refresh_processes(),
        KeyCode::Char('K') => {
            if let Some(p) = app.filtered_processes().get(app.proc_selected) {
                app.modal = Modal::KillConfirm(KillConfirm {
                    pid: p.pid,
                    name: p.name.clone(),
                    ports: p.ports.clone(),
                    force_default: true,
                });
            }
        }
        KeyCode::Char('x') | KeyCode::Delete => {
            if let Some(p) = app.filtered_processes().get(app.proc_selected) {
                app.modal = Modal::KillConfirm(KillConfirm {
                    pid: p.pid,
                    name: p.name.clone(),
                    ports: p.ports.clone(),
                    force_default: false,
                });
            }
        }
        _ => {}
    }
}

fn handle_disk_tab_key(app: &mut AppState, key: KeyEvent) {
    let len = app.disk_entries.len();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.disk_selected = (app.disk_selected + 1) % len;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            app.disk_selected = app.disk_selected.checked_sub(1).unwrap_or(len - 1);
        }
        KeyCode::PageDown if len > 0 => {
            app.disk_selected = (app.disk_selected + PAGE_STEP).min(len - 1);
        }
        KeyCode::PageUp if len > 0 => {
            app.disk_selected = app.disk_selected.saturating_sub(PAGE_STEP);
        }
        KeyCode::Home if len > 0 => app.disk_selected = 0,
        KeyCode::End if len > 0 => app.disk_selected = len - 1,
        KeyCode::Enter => {
            if let Some(entry) = app.disk_entries.get(app.disk_selected)
                && entry.is_dir
            {
                app.disk_cwd = entry.path.clone();
                app.refresh_disk();
            }
        }
        KeyCode::Backspace => {
            if let Some(parent) = app.disk_cwd.parent() {
                app.disk_cwd = parent.to_path_buf();
                app.refresh_disk();
            }
        }
        KeyCode::Char('o') => {
            if let Some(entry) = app.disk_entries.get(app.disk_selected) {
                let target = entry.path.display().to_string();
                let _ = exec::open_paths(std::slice::from_ref(&target));
                app.status_msg = format!("Opened {target}");
            }
        }
        KeyCode::Char('r') => app.refresh_disk(),
        _ => {}
    }
}

fn handle_network_tab_key(app: &mut AppState, key: KeyEvent) {
    let len = app.visible_interfaces().len();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.net_selected = (app.net_selected + 1) % len;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            app.net_selected = app.net_selected.checked_sub(1).unwrap_or(len - 1);
        }
        KeyCode::PageDown if len > 0 => {
            app.net_selected = (app.net_selected + PAGE_STEP).min(len - 1);
        }
        KeyCode::PageUp if len > 0 => {
            app.net_selected = app.net_selected.saturating_sub(PAGE_STEP);
        }
        KeyCode::Home if len > 0 => app.net_selected = 0,
        KeyCode::End if len > 0 => app.net_selected = len - 1,
        KeyCode::Char('a') => {
            app.net_show_all = !app.net_show_all;
            app.net_selected = 0;
        }
        KeyCode::Char('r') => app.refresh_network(),
        _ => {}
    }
}
