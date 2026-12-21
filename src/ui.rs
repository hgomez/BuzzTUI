//! UI rendering: header, KPI cards, 12-month chart, sparklines,
//! monthly table and status bar.

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{BarChart, Block, Borders, Cell, Gauge, Paragraph, Row, Sparkline, Table},
};

use crate::app::App;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;

pub fn render(f: &mut Frame, app: &mut App) {
    let areas = Layout::vertical([
        Constraint::Length(1), // header
        Constraint::Length(5), // KPI cards
        Constraint::Min(9),    // growth chart (bars)
        Constraint::Min(7),    // sparklines + gauge
        Constraint::Min(0),    // monthly table (can stretch)
        Constraint::Length(1), // status bar
    ])
    .split(f.area());

    render_header(f, app, areas[0]);
    render_kpis(f, app, areas[1]);
    render_growth_chart(f, app, areas[2]);
    render_sparklines(f, app, areas[3]);
    render_table(f, app, areas[4]);
    render_status(f, app, areas[5]);
}

// ---------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------

fn render_header(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.dashboard.profile;
    let line = Line::from(vec![
        Span::styled(
            " BuzzTUI ",
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {} ", p.name),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("· {}", p.headline), Style::new().fg(MUTED)),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

// ---------------------------------------------------------------------------
// KPI cards (latest month)
// ---------------------------------------------------------------------------

fn render_kpis(f: &mut Frame, app: &App, area: Rect) {
    let cards = Layout::horizontal([
        Constraint::Percentage(25),
        Constraint::Percentage(25),
        Constraint::Percentage(25),
        Constraint::Percentage(25),
    ])
    .split(area);

    let (latest, previous) = (app.dashboard.latest(), app.dashboard.previous());

    f.render_widget(
        kpi_card(
            "FOLLOWERS",
            latest
                .map(|l| fmt_count(l.total_followers))
                .unwrap_or_else(|| "—".into()),
            numeric_delta(latest, previous, |l| l.total_followers),
        ),
        cards[0],
    );
    f.render_widget(
        kpi_card(
            "IMPRESSIONS (MONTH)",
            latest
                .map(|l| fmt_count(l.impressions))
                .unwrap_or_else(|| "—".into()),
            numeric_delta(latest, previous, |l| l.impressions),
        ),
        cards[1],
    );
    f.render_widget(
        kpi_card(
            "PROFILE VIEWS (MONTH)",
            latest
                .map(|l| fmt_count(l.profile_views))
                .unwrap_or_else(|| "—".into()),
            numeric_delta(latest, previous, |l| l.profile_views),
        ),
        cards[2],
    );
    f.render_widget(
        kpi_card(
            "REACTIONS (MONTH)",
            latest
                .map(|l| fmt_count(l.reactions))
                .unwrap_or_else(|| "—".into()),
            numeric_delta(latest, previous, |l| l.reactions),
        ),
        cards[3],
    );
}

/// Delta between the latest month and the previous one for a given field.
fn numeric_delta(
    latest: Option<&crate::data::MonthStats>,
    previous: Option<&crate::data::MonthStats>,
    field: fn(&crate::data::MonthStats) -> u64,
) -> Option<i64> {
    match (latest, previous) {
        (Some(l), Some(p)) => Some(field(l) as i64 - field(p) as i64),
        _ => None,
    }
}

fn kpi_card(title: &str, value: String, delta: Option<i64>) -> Paragraph<'static> {
    let mut lines = vec![
        Line::from(Span::styled(title.to_string(), Style::new().fg(MUTED))),
        Line::from(Span::styled(
            value,
            Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
        )),
    ];

    match delta {
        Some(d) => {
            let (arrow, color) = if d >= 0 {
                ("▲", Color::Green)
            } else {
                ("▼", Color::Red)
            };
            lines.push(Line::from(Span::styled(
                format!("{} {} vs last month", arrow, fmt_signed(d)),
                Style::new().fg(color),
            )));
        }
        None => lines.push(Line::from(Span::styled("—", Style::new().fg(MUTED)))),
    }

    Paragraph::new(lines).alignment(Alignment::Center).block(
        Block::new()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(MUTED)),
    )
}

// ---------------------------------------------------------------------------
// 12-month growth chart (bars: new followers per month)
// ---------------------------------------------------------------------------

fn render_growth_chart(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::new()
        .title(" Follower growth — new followers per month (12 months) ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(MUTED));

    let data: Vec<(&str, u64)> = app
        .dashboard
        .months
        .iter()
        .map(|m| (m.label.as_str(), m.new_followers))
        .collect();

    let chart = BarChart::default()
        .data(&data)
        .bar_style(Style::new().fg(ACCENT))
        .bar_gap(1);

    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(chart, inner);
}

// ---------------------------------------------------------------------------
// Sparklines: follower trend + engagement rate
// ---------------------------------------------------------------------------

fn render_sparklines(f: &mut Frame, app: &App, area: Rect) {
    let cols =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).split(area);

    // --- Left panel: follower trend ---
    let block = Block::new()
        .title(" Follower trend (12 months) ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(MUTED));
    let inner = block.inner(cols[0]);
    f.render_widget(block, cols[0]);

    let rows = Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).split(inner);
    let totals: Vec<u64> = app
        .dashboard
        .months
        .iter()
        .map(|m| m.total_followers)
        .collect();
    f.render_widget(
        Sparkline::default().data(totals).style(ACCENT),
        rows[0].inner(Margin::new(1, 0)),
    );

    if let (Some(first), Some(last)) = (app.dashboard.months.first(), app.dashboard.latest()) {
        let growth = last.total_followers as i64 - first.total_followers as i64;
        let caption = Line::from(vec![
            Span::styled(
                format!(
                    " {} → {} ",
                    fmt_count(first.total_followers),
                    fmt_count(last.total_followers)
                ),
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("({} over 12 months)", fmt_signed(growth)),
                Style::new().fg(if growth >= 0 {
                    Color::Green
                } else {
                    Color::Red
                }),
            ),
        ]);
        f.render_widget(Paragraph::new(caption), rows[1]);
    }

    // --- Right panel: engagement rate ---
    let block = Block::new()
        .title(" Engagement rate (12 months) ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(MUTED));
    let inner = block.inner(cols[1]);
    f.render_widget(block, cols[1]);

    let rows = Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).split(inner);
    let rates: Vec<u64> = app
        .dashboard
        .months
        .iter()
        .map(|m| (m.engagement_rate * 100.0) as u64)
        .collect();
    f.render_widget(
        Sparkline::default().data(rates).style(Color::Magenta),
        rows[0].inner(Margin::new(1, 0)),
    );

    if let Some(last) = app.dashboard.latest() {
        // Gauge scale: 0 to 5 %
        let gauge = Gauge::default()
            .ratio((last.engagement_rate / 5.0).clamp(0.0, 1.0))
            .label(format!("{:.1} % (last month)", last.engagement_rate))
            .gauge_style(Style::new().fg(Color::Green).add_modifier(Modifier::BOLD));
        f.render_widget(gauge, rows[1].inner(Margin::new(1, 0)));
    }
}

// ---------------------------------------------------------------------------
// Monthly table
// ---------------------------------------------------------------------------

fn render_table(f: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::new()
        .title(" Monthly breakdown ")
        .borders(Borders::ALL)
        .border_style(Style::new().fg(MUTED));

    let header = Row::new(vec![
        Cell::from("Month"),
        Cell::from("Followers"),
        Cell::from("Δ"),
        Cell::from("Impressions"),
        Cell::from("Profile views"),
        Cell::from("Reactions"),
        Cell::from("Engagement"),
    ])
    .style(Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = app
        .dashboard
        .months
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let delta = app.follower_delta(i);
            Row::new(vec![
                Cell::from(m.label.clone()),
                Cell::from(fmt_count(m.total_followers)),
                Cell::from(delta.map(fmt_signed).unwrap_or_else(|| "—".into())),
                Cell::from(fmt_count(m.impressions)),
                Cell::from(fmt_count(m.profile_views)),
                Cell::from(fmt_count(m.reactions)),
                Cell::from(format!("{:.1} %", m.engagement_rate)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(9),
            Constraint::Length(11),
            Constraint::Length(8),
            Constraint::Length(14),
            Constraint::Length(13),
            Constraint::Length(12),
            Constraint::Min(8),
        ],
    )
    .header(header)
    .highlight_symbol("▶ ")
    .row_highlight_style(
        Style::new()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    );

    app.table_state.select(Some(app.selected));

    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_stateful_widget(table, inner, &mut app.table_state);
}

// ---------------------------------------------------------------------------
// Status bar
// ---------------------------------------------------------------------------

fn render_status(f: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::horizontal([Constraint::Min(0), Constraint::Length(24)]).split(area);

    // A reload failure takes over the help line until the next success: it is
    // more useful to show why the data did not change than the key bindings.
    let left = if let Some(error) = &app.reload_error {
        Line::from(Span::styled(
            format!(" ⚠ {error} "),
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
        ))
    } else {
        Line::from(vec![
            Span::styled(
                " ←/→ ",
                Style::new()
                    .fg(Color::Black)
                    .bg(MUTED)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" month  ", Style::new().fg(MUTED)),
            Span::styled(
                " R ",
                Style::new()
                    .fg(Color::Black)
                    .bg(MUTED)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" reload  ", Style::new().fg(MUTED)),
            Span::styled(
                " Q ",
                Style::new()
                    .fg(Color::Black)
                    .bg(MUTED)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" quit", Style::new().fg(MUTED)),
        ])
    };
    f.render_widget(Paragraph::new(left), cols[0]);

    if let Some(m) = app.selected_month() {
        let label = Line::from(Span::styled(
            format!(" {} ", m.label),
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ));
        f.render_widget(Paragraph::new(label).alignment(Alignment::Right), cols[1]);
    }
}

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

/// Formats a number with commas as thousands separators (en-US).
fn fmt_count(n: u64) -> String {
    let s = n.to_string();
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*c);
    }
    out
}

/// Formats a signed delta, e.g. "+84" or "-12".
fn fmt_signed(d: i64) -> String {
    format!("{:+}", d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Dashboard;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn renders_without_panic() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(Dashboard::sample(), None);
        terminal.draw(|f| render(f, &mut app)).unwrap();

        // The UI must contain the expected elements.
        let buf = terminal.backend().buffer();
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("BuzzTUI"), "missing header");
        assert!(text.contains("FOLLOWERS"), "missing followers card");
        assert!(text.contains("Follower growth"), "missing 12-month chart");
        assert!(text.contains("Monthly breakdown"), "missing table");
    }

    #[test]
    fn status_bar_shows_reload_error() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(Dashboard::sample(), None);
        app.reload_error = Some("reload failed — keeping previous data (invalid JSON)".to_string());
        terminal.draw(|f| render(f, &mut app)).unwrap();

        let buf = terminal.backend().buffer();
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("reload failed"), "missing reload error");
        // The month badge stays available on the right.
        assert!(text.contains("Dec"), "missing month badge");
    }

    #[test]
    fn navigation_wraps_around() {
        let mut app = App::new(Dashboard::sample(), None);
        let n = app.dashboard.months.len();
        assert_eq!(app.selected, n - 1);
        app.previous_month();
        assert_eq!(app.selected, n - 2);
        app.next_month();
        assert_eq!(app.selected, n - 1);
        app.next_month(); // wraps to the beginning
        assert_eq!(app.selected, 0);
        app.previous_month(); // wraps to the end
        assert_eq!(app.selected, n - 1);
    }
}
