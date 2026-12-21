//! BuzzTUI — a TUI dashboard for LinkedIn statistics.
//!
//! Usage:
//!   cargo run                  # loads data/stats.json (or sample data)
//!   cargo run -- path.json     # loads a specific stats file

mod app;
mod data;
mod ui;

use std::io;
use std::time::Duration;

use crossterm::cursor::Show;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::data::Dashboard;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load data before entering the alternate screen. The path is kept so
    // that `R` reloads the same file (not only the default one).
    let (dashboard, source) = match std::env::args().nth(1) {
        Some(path) => {
            let source = std::path::PathBuf::from(path);
            let dashboard = Dashboard::load_from(&source).unwrap_or_else(|e| {
                eprintln!("{} — using sample data.", e);
                Dashboard::sample()
            });
            (dashboard, Some(source))
        }
        None => (Dashboard::load_default(), None),
    };

    // Safety net: restore the terminal in case of a panic.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    enable_raw_mode()?;
    let mut app = app::App::new(dashboard, source);
    let result = run(&mut app);

    // Restore the terminal on both the success and the error path: without
    // this, any failure between raw mode and the first successful draw would
    // leave the terminal in raw mode (no echo, dead keys).
    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen);
    let _ = execute!(io::stdout(), Show);

    result
}

fn run(app: &mut app::App) -> Result<(), Box<dyn std::error::Error>> {
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    loop {
        terminal.draw(|f| ui::render(f, app))?;

        if event::poll(Duration::from_millis(250))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                // Ctrl+C does not generate a signal in raw mode: handle it
                // explicitly, alongside the documented quit keys.
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(());
                }
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Left => app.previous_month(),
                KeyCode::Right => app.next_month(),
                KeyCode::Char('r') | KeyCode::Char('R') => app.reload(),
                _ => {}
            }
        }
    }
}
