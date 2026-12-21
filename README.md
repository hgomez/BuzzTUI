# BuzzTUI

[![Plumber Score](https://score.getplumber.io/github.com/hgomez/BuzzTUI.svg)](https://score.getplumber.io/github.com/hgomez/BuzzTUI)

A terminal dashboard (**Rust + Ratatui**) to visualize your LinkedIn statistics,
with a **12-month** progress chart.

![BuzzTUI dashboard](docs/BuzzTUI.png)

## Features

- **KPI cards**: followers, impressions, profile views, reactions (last
  calendar month), with delta vs the previous month (▲ green / ▼ red).
- **Growth chart**: new followers gained each month (bars).
- **Sparklines**: follower trend and engagement rate over 12 months + a current
  engagement gauge.
- **Monthly table**: full detail, month selectable from the keyboard.

## Running the app

```bash
cargo run
```

Load a specific stats file:

```bash
cargo run -- path/to/stats.json
```

## Keyboard shortcuts

| Key | Action |
|-----|--------|
| `←` / `→` | previous / next month (table highlight) |
| `R` | reload data from disk |
| `Q`, `Esc` or `Ctrl+C` | quit |

## Data format

The app reads `data/stats.json` (or the file passed as an argument):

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

- `months`: 12 entries, one per month (oldest to newest).
- If the file is missing or invalid, a sample dataset is used (an invalid
  file is reported on stderr at startup).
- An explicit reload (`R`) is strict: if the file is missing or invalid, the
  currently displayed data is kept and the error is shown in the status bar
  instead of silently falling back to the sample dataset.

## Getting your real LinkedIn data

1. On LinkedIn: **Settings & privacy** → **Get a copy of your data**.
2. LinkedIn emails you a ZIP archive with your statistics as CSV/XLSX.
3. Convert it with the provided converter (see below), then run the app.

> LinkedIn does not provide a simple public API for these statistics, so the app
> stays offline and relies on your exports.

## Converter `tools/convert_linkedin`

Converts a LinkedIn export (CSV/XLSX/ZIP) into `stats.json`. The converter is
**keyword-driven**: it detects columns by their name (impressions, reactions,
comments, date…) rather than by position, so it tolerates LinkedIn's format
variants.

```bash
# From the LinkedIn ZIP archive:
cargo run -p convert-linkedin -- Data.zip --name "Henri" --out data/stats.json

# From an already-unpacked folder, setting your current follower total:
cargo run -p convert-linkedin -- ./my-export/ --followers 1401

# Demo without real data (generates a fake export + validates the output):
cargo run -p convert-linkedin -- --selftest
```

Options:

| Option | Description |
|--------|-------------|
| `--out PATH` | output JSON file (default `data/stats.json`) |
| `--name NAME` | name shown in the header |
| `--headline TEXT` | profile subtitle |
| `--followers N` | current follower total (if the export has no history) |
| `--selftest` | tests the pipeline with synthetic data |

What the converter extracts:
- **posts/shares file** (impressions, reactions, comments, clicks)
  → aggregated month by month.
- **followers/connections file with a date** → real follower total per month,
  growth computed automatically.
- otherwise, follower total = `--followers` (flat) with a warning.

> **Profile views** are rarely included in LinkedIn exports: the column is only
> filled if a "profile view" field exists. XLSX support is built in (`calamine`):
> no optional Python dependency is needed.
>
> The converter extracts ZIP archives defensively: entries with unsafe paths
> (`../…`) are skipped and archives whose uncompressed size exceeds 500 MB are
> rejected. `stats.json` is written atomically (temp file + rename).

## Continuous integration

GitHub Actions (`.github/workflows/ci.yml`) runs on every push / pull request to
`main`/`master`, across `ubuntu-latest` and `macos-latest`:

- `cargo fmt --all --check` — formatting
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — lint (warnings are errors)
- `cargo test --workspace --all-targets --locked` — tests
- `cargo build --workspace --release --locked` — release build

Dependencies are cached with `Swatinem/rust-cache@v2`.

The CI/CD security score is gated too (`.github/workflows/plumber.yml`): the
official `getplumber/plumber` action runs on every push / pull request, fails
the job below **100 points**, and publishes the live score badge above
(see `docs/DECISIONS.md`, D-013).

> Before the first push, run `cargo fmt` locally so the formatting check passes.

## Project structure

```
src/
  main.rs   — entry point, event loop, terminal restoration
  app.rs    — application state (selected month, deltas)
  data.rs   — data model + JSON loading + sample data
  ui.rs     — Ratatui rendering (KPI, bars, sparklines, table, status) + tests
tools/
  convert_linkedin/ — convert LinkedIn export (CSV/XLSX/ZIP) → stats.json
data/
  stats.json — your statistics
AGENTS.md     — guidance for AI agents working on this repo
CHANGELOG.md  — version history (Keep a Changelog format)
docs/
  DECISIONS.md  — decision log (rationale behind key choices)
  BuzzTUI.png   — TUI screenshot (embedded above)
.github/
  workflows/ci.yml — CI workflow (fmt, clippy, test, build)
  workflows/plumber.yml — CI/CD security scan (Plumber gate + badge)
```