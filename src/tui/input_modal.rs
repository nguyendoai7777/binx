use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::tui::state::{AppState, Modal};

pub fn handle_arg_modal_key(app: &mut AppState, key: KeyEvent) {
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

pub fn handle_kill_modal_key(app: &mut AppState, key: KeyEvent) {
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
            app.request_processes_refresh(false);
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            app.modal = Modal::None;
            app.execute_binx_command("pkill", &format!("-9 {pid}"));
            app.status_msg = format!("Force-killed {name} (PID {pid}) + children");
            app.request_processes_refresh(false);
        }
        _ => {}
    }
}

pub fn handle_copy_modal_key(app: &mut AppState, key: KeyEvent) {
    let Modal::CopyMenu(ref mut menu) = app.modal else {
        return;
    };
    let len = menu.items.len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
        }
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            menu.selected = (menu.selected + 1) % len;
        }
        KeyCode::Up | KeyCode::Char('k') if len > 0 => {
            menu.selected = menu.selected.checked_sub(1).unwrap_or(len - 1);
        }
        KeyCode::Enter => {
            let picked = menu
                .items
                .get(menu.selected)
                .map(|item| (item.is_cancel, item.label, item.value.clone()));
            if let Some((is_cancel, label, val)) = picked {
                if is_cancel {
                    app.modal = Modal::None;
                } else if let Some(text) = val {
                    app.modal = Modal::None;
                    app.copy_text(label, &text);
                }
            }
        }
        KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            let lower = ch.to_ascii_lowercase();
            let matched = menu
                .items
                .iter()
                .find(|item| item.key == Some(lower) && item.value.is_some())
                .map(|item| (item.label, item.value.clone().unwrap_or_default()));
            if let Some((label, text)) = matched {
                app.modal = Modal::None;
                app.copy_text(label, &text);
            }
        }
        _ => {}
    }
}
