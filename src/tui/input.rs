use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::exec;
use crate::tui::clipboard::{build_copy_menu, current_row_copy_text};
use crate::tui::input_modal::{handle_arg_modal_key, handle_copy_modal_key, handle_kill_modal_key};
use crate::tui::state::{
    ActiveTab, AppState, ArgPrompt, FocusPane, KillConfirm, Modal, command_needs_args,
};

const PAGE_STEP: usize = 15;

/// Trả về `true` nếu cần thoát TUI.
pub fn handle_key(app: &mut AppState, key: KeyEvent) -> bool {
    match &mut app.modal {
        Modal::Help => {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
            ) {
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
        Modal::CopyMenu(_) => {
            handle_copy_modal_key(app, key);
            return false;
        }
        Modal::None => {}
    }

    // Phím copy toàn cục: Ctrl+O (copy cả dòng) và Ctrl+Y (mở menu chọn copy kiểu lazygit)
    // Hoạt động cả khi đang ở chế độ tìm kiếm.
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('o') | KeyCode::Char('O') => {
                if let Some((label, text)) = current_row_copy_text(app) {
                    app.copy_text(&label, &text);
                } else {
                    app.status_msg = "Nothing selected to copy".to_string();
                }
                return false;
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                if let Some(menu) = build_copy_menu(app) {
                    app.modal = Modal::CopyMenu(menu);
                } else {
                    app.status_msg = "Nothing selected to copy".to_string();
                }
                return false;
            }
            _ => {}
        }
    }

    // Phím chức năng có Ctrl / Alt của tab Processes hoạt động cả khi đang gõ search.
    if app.tab == ActiveTab::Processes && handle_processes_shortcut(app, key) {
        return false;
    }

    // Chế độ đang gõ ô lọc ở Commands hoặc Processes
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
        KeyCode::Left => {
            app.focus = FocusPane::Left;
            return false;
        }
        KeyCode::Right => {
            app.focus = FocusPane::Right;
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
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        if matches!(key.code, KeyCode::Char('u') | KeyCode::Char('U')) {
            app.proc_filter.clear();
            app.proc_selected = 0;
        }
        return;
    }

    let len = app.filtered_processes().len();
    match key.code {
        KeyCode::Esc => {
            app.proc_filter.clear();
            app.proc_filtering = false;
            app.proc_selected = 0;
        }
        KeyCode::Enter => {
            app.proc_filtering = false;
        }
        KeyCode::Down if len > 0 => {
            app.proc_selected = (app.proc_selected + 1) % len;
        }
        KeyCode::Up if len > 0 => {
            app.proc_selected = app.proc_selected.checked_sub(1).unwrap_or(len - 1);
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

/// Xử lý tổ hợp phím chức năng (Ctrl / Alt) của tab Processes.
/// Trả về `true` nếu phím đã được xử lý (chạy được cả khi đang ở chế độ tìm kiếm).
fn handle_processes_shortcut(app: &mut AppState, key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    // Ctrl+Shift+F hoặc Alt+F: mở chế độ tìm kiếm
    if ((ctrl && shift) || alt) && matches!(key.code, KeyCode::Char('f') | KeyCode::Char('F')) {
        app.proc_filtering = true;
        return true;
    }

    if !ctrl && !alt {
        return false;
    }

    match key.code {
        // Ctrl+F: Freeze / Resume live 1s
        KeyCode::Char('f') | KeyCode::Char('F') if ctrl && !shift => {
            app.proc_frozen = !app.proc_frozen;
            if app.proc_frozen {
                app.status_msg = "Frozen (press Ctrl+F to resume live 1s)".to_string();
            } else {
                app.request_processes_refresh(true);
            }
            true
        }
        // Ctrl+X: Force kill (-9) process đang chọn + toàn bộ tiến trình con
        KeyCode::Char('x') | KeyCode::Char('X') => {
            if let Some(p) = app.filtered_processes().get(app.proc_selected) {
                app.modal = Modal::KillConfirm(KillConfirm {
                    pid: p.pid,
                    name: p.name.clone(),
                    ports: p.ports.clone(),
                });
            }
            true
        }
        // Ctrl+S: đổi thứ tự Sort
        KeyCode::Char('s') | KeyCode::Char('S') => {
            app.proc_sort = app.proc_sort.next();
            app.proc_selected = 0;
            true
        }
        // Ctrl+P: bật / tắt chỉ hiện process đang mở port
        KeyCode::Char('p') | KeyCode::Char('P') => {
            app.proc_only_ports = !app.proc_only_ports;
            app.proc_selected = 0;
            true
        }
        // Ctrl+R: làm mới danh sách process
        KeyCode::Char('r') | KeyCode::Char('R') => {
            app.request_processes_refresh(false);
            true
        }
        _ => false,
    }
}

fn handle_processes_tab_key(app: &mut AppState, key: KeyEvent) {
    if app.focus == FocusPane::Right {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                app.proc_detail_scroll = app.proc_detail_scroll.saturating_add(1);
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.proc_detail_scroll = app.proc_detail_scroll.saturating_sub(1);
                return;
            }
            KeyCode::Home => {
                app.proc_detail_scroll = 0;
                return;
            }
            _ => {}
        }
    }

    let len = app.filtered_processes().len();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.proc_selected = (app.proc_selected + 1) % len;
            app.proc_detail_scroll = 0;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            app.proc_selected = app.proc_selected.checked_sub(1).unwrap_or(len - 1);
            app.proc_detail_scroll = 0;
        }
        KeyCode::PageDown if len > 0 => {
            app.proc_selected = (app.proc_selected + PAGE_STEP).min(len - 1);
            app.proc_detail_scroll = 0;
        }
        KeyCode::PageUp if len > 0 => {
            app.proc_selected = app.proc_selected.saturating_sub(PAGE_STEP);
            app.proc_detail_scroll = 0;
        }
        KeyCode::Home if len > 0 => {
            app.proc_selected = 0;
            app.proc_detail_scroll = 0;
        }
        KeyCode::End if len > 0 => {
            app.proc_selected = len - 1;
            app.proc_detail_scroll = 0;
        }
        KeyCode::Char('/') => app.proc_filtering = true,
        KeyCode::Delete => {
            if let Some(p) = app.filtered_processes().get(app.proc_selected) {
                app.modal = Modal::KillConfirm(KillConfirm {
                    pid: p.pid,
                    name: p.name.clone(),
                    ports: p.ports.clone(),
                });
            }
        }
        _ => {}
    }
}

fn handle_disk_tab_key(app: &mut AppState, key: KeyEvent) {
    if app.focus == FocusPane::Right {
        let vol_len = app.volumes.len();
        match key.code {
            KeyCode::Down | KeyCode::Char('j') if vol_len > 0 => {
                app.disk_vol_selected = (app.disk_vol_selected + 1) % vol_len;
                return;
            }
            KeyCode::Up | KeyCode::Char('k') if vol_len > 0 => {
                app.disk_vol_selected = app
                    .disk_vol_selected
                    .checked_sub(1)
                    .unwrap_or(vol_len - 1);
                return;
            }
            _ => {}
        }
    }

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
                app.request_disk_refresh();
            }
        }
        KeyCode::Backspace => {
            if let Some(parent) = app.disk_cwd.parent() {
                app.disk_cwd = parent.to_path_buf();
                app.request_disk_refresh();
            }
        }
        KeyCode::Char('o') => {
            if let Some(entry) = app.disk_entries.get(app.disk_selected) {
                let target = entry.path.display().to_string();
                let _ = exec::open_paths(std::slice::from_ref(&target));
                app.status_msg = format!("Opened {target}");
            }
        }
        KeyCode::Char('r') => app.request_disk_refresh(),
        _ => {}
    }
}

fn handle_network_tab_key(app: &mut AppState, key: KeyEvent) {
    if app.focus == FocusPane::Right {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                app.net_detail_scroll = app.net_detail_scroll.saturating_add(1);
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.net_detail_scroll = app.net_detail_scroll.saturating_sub(1);
                return;
            }
            KeyCode::Home => {
                app.net_detail_scroll = 0;
                return;
            }
            _ => {}
        }
    }

    let len = app.visible_interfaces().len();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.net_selected = (app.net_selected + 1) % len;
            app.net_detail_scroll = 0;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            app.net_selected = app.net_selected.checked_sub(1).unwrap_or(len - 1);
            app.net_detail_scroll = 0;
        }
        KeyCode::PageDown if len > 0 => {
            app.net_selected = (app.net_selected + PAGE_STEP).min(len - 1);
            app.net_detail_scroll = 0;
        }
        KeyCode::PageUp if len > 0 => {
            app.net_selected = app.net_selected.saturating_sub(PAGE_STEP);
            app.net_detail_scroll = 0;
        }
        KeyCode::Home if len > 0 => {
            app.net_selected = 0;
            app.net_detail_scroll = 0;
        }
        KeyCode::End if len > 0 => {
            app.net_selected = len - 1;
            app.net_detail_scroll = 0;
        }
        KeyCode::Char('a') => {
            app.net_show_all = !app.net_show_all;
            app.net_selected = 0;
        }
        KeyCode::Char('r') => app.request_network_refresh(),
        _ => {}
    }
}
