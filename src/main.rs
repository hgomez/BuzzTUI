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

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::data::Dashboard;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load data before entering the alternate screen.
    let dashboard = match std::env::args().nth(1) {
        Some(path) => Dashboard::load_from(&path).unwrap_or_else(|e| {
            eprintln!("{} — using sample data.", e);
            Dashboard::sample()
        }),
        None => Dashboard::load_default(),
    };

    // Safety net: restore the terminal in case of a panic.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = app::App::new(dashboard);
    let result = run(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn run(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut app::App,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        terminal.draw(|f| ui::render(f, app))?;

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                        KeyCode::Left => app.previous_month(),
                        KeyCode::Right => app.next_month(),
                        KeyCode::Char('r') | KeyCode::Char('R') => app.reload(),
                        _ => {}
                    }
                }
            }
        }
    }
}
