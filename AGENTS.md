# AGENTS.md

Guidance for AI coding agents (and humans) working on **BuzzTUI**.

## What this is

BuzzTUI is a terminal dashboard (TUI) written in **Rust + Ratatui** that
visualizes LinkedIn statistics with a **12-month** progress chart. LinkedIn has
no simple public API for these stats, so the app is **offline**: it reads a
local JSON file (`data/stats.json`) derived from a LinkedIn data export, and
falls back to a built-in sample dataset otherwise.

## Tech stack

| Concern        | Choice                                      |
| -------------- | ------------------------------------------- |
| Language       | Rust (edition 2024)                         |
| TUI rendering  | `ratatui` 0.29                              |
| Terminal/input | `crossterm` 0.28                            |
| Data           | `serde` + `serde_json`                      |
| Converter      | Rust binary `convert-linkedin` (`csv`, `calamine`, `zip`) |

## Commands

```bash
cargo run                      # run with data/stats.json (or sample data)
cargo run -- path/to.json      # run with a specific stats file
cargo build --release          # release build -> target/release/buzztui
cargo test                     # unit tests (in src/ui.rs)
cargo clippy                   # lint; must stay warning-free

cargo run -p convert-linkedin -- --selftest                        # converter demo/validation
cargo run -p convert-linkedin -- Data.zip --out data/stats.json    # real export -> JSON
```

## Architecture

```
src/
  main.rs   entry point, event loop, terminal setup/restore, panic hook
  app.rs    App state: selected month, TableState, navigation, reload
  data.rs   Profile / MonthStats / Dashboard models, JSON loading, sample data
  ui.rs     all Ratatui rendering + unit tests
tools/
  convert_linkedin/     Rust converter: LinkedIn export (CSV/XLSX/ZIP) -> stats.json
data/
  stats.json            the stats the app reads
docs/
  DECISIONS.md          decision log (rationale behind key choices)
```

## Conventions

- **Language:** everything in the repo is **English** — UI labels, code comments,
  README, CLI help, error messages. Do not introduce French text.
- **Numbers:** formatted with comma thousands separators (en-US) via `fmt_count`.
- **Months:** English abbreviations (`Jan`, `Feb`, … `Dec`).
- **Colors:** `ACCENT = Cyan`, `MUTED = DarkGray` (defined in `src/ui.rs`).
- Keep `cargo clippy` warning-free and `cargo test` green before finishing a change.

## Data format (the contract)

`data/stats.json` — this schema is shared by the Rust app (`src/data.rs`) and
the Rust converter (`tools/convert_linkedin/src/convert.rs`):

```json
{
  "profile": { "name": "Henri", "headline": "Rust developer" },
  "months": [
    {
      "label": "Jan",
      "total_followers": 860,
      "new_followers": 18,
      "impressions": 12400,
      "profile_views": 140,
      "reactions": 260,
      "engagement_rate": 2.1
    }
  ]
}
```

`months` must contain **12 entries**, oldest → newest.

## Ratatui 0.29 gotchas (important)

These bit burned us once; keep them in mind when editing `src/ui.rs`:

- Build widgets with `Default::default()` + fluent setters (`.data()`,
  `.style()`, `.ratio()`, `.gauge_style()`). There is **no `::new()`** for
  `BarChart` / `Sparkline` / `Gauge` in 0.29.
- Use `Margin::new(rows, cols)` — `Margin::horizontal(n)` does not exist.
- `render(f, app: &mut App)` takes `&mut App`, because `render_stateful_widget`
  requires `&mut TableState`.
- `TableState` lives in `App` and is persisted across renders (Ratatui needs a
  stable state object).
- Use `row_highlight_style`, not the deprecated `highlight_style`.
- Compute `block.inner(area)` **before** `f.render_widget(block, area)` to avoid
  a borrow-after-move.

## Keyboard shortcuts

`←` / `→` previous / next month · `R` reload · `Q` / `Esc` / `Ctrl+C` quit.

## Commit & PR conventions

This project follows **Conventional Commits** (`<type>: <description>`):

| Type | Use for |
|------|---------|
| `feat` | a new feature |
| `fix` | a bug fix |
| `docs` | documentation only |
| `style` | formatting, no logic change |
| `refactor` | code restructure, no behavior change |
| `perf` | performance improvement |
| `test` | adding or fixing tests |
| `chore` | tooling, dependencies, misc maintenance |

Rules:
- Use the imperative mood ("add", not "added").
- Keep the subject line ≤ 72 chars; explain *why* in the body when non-obvious.
- Reference a decision when relevant (e.g. `refactor ui (D-003)`).

### Pull requests
- Keep PRs focused — one concern per PR.
- Update `CHANGELOG.md` under `[Unreleased]` for user-facing changes.
- Ensure `cargo test` and `cargo clippy` pass (warning-free).
- Flag any data-schema change: it affects both `src/data.rs` and
  `tools/convert_linkedin/src/convert.rs` (they share the same contract).

## Decisions & history

See `docs/DECISIONS.md` for the rationale behind the key choices (offline data,
English language, Ratatui 0.29 API, converter design, sample fallback, testing
strategy, rename to BuzzTUI, UI layout).