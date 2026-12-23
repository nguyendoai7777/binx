mod clipboard;
mod dialogs;
mod input;
mod input_modal;
mod render;
mod render_extra;
mod render_proc;
mod state;
mod types;
mod worker;

use std::io;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::tui::input::handle_key;
use crate::tui::state::{ActiveTab, AppState, Modal};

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
    // Bật chế độ phân biệt tổ hợp phím (vd Ctrl+Shift+F vs Ctrl+F) nếu terminal hỗ trợ.
    let enhanced_keys = execute!(
        stdout,
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    )
    .is_ok();

    let backend = CrosstermBackend::new(stdout);
    let result = match Terminal::new(backend) {
        Ok(mut terminal) => run_event_loop(&mut terminal),
        Err(err) => Err(err),
    };

    if enhanced_keys {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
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
        app.poll_worker();

        // Chỉ đo realtime mỗi 1s khi đang ở tab Processes và không mở modal;
        // chuyển sang tab khác là ngừng đo ngay lập tức.
        if app.tab != prev_tab {
            prev_tab = app.tab;
            if app.tab == ActiveTab::Processes {
                last_proc_tick = Instant::now();
            }
        } else if app.tab == ActiveTab::Processes
            && !app.proc_frozen
            && !app.proc_loading
            && matches!(app.modal, Modal::None)
            && last_proc_tick.elapsed() >= Duration::from_secs(1)
        {
            app.request_processes_refresh(false);
            last_proc_tick = Instant::now();
        }

        terminal.draw(|f| render::draw(f, &app))?;

        if !event::poll(Duration::from_millis(50))? {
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
