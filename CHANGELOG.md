# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] — 2026-12-28

### Fixed

- Upgrade `zip` from 2 to 9 in `convert-linkedin`, closing 6 RUSTSEC advisories
  on ZIP extraction (symlink escape, SUID/SGID preservation, unauthenticated
  AES entries, process abort).
- `R` (reload) now reloads the file the app was started with: previously,
  `cargo run -- my-file.json` followed by `R` reloaded `data/stats.json`
  instead.
- The converter no longer distorts follower history when the export contains
  several follower/connection files: the richest dated stream is used and the
  others are ignored with a warning (streams are never summed — a person
  listed in both a Followers and a Connections file would be counted twice).
- The converter warns when a file carries profile-view data but no
  impressions/reactions column, instead of dropping it silently.
- The UI no longer labels calendar-month figures as "30D" / "last 30 days":
  KPI cards now read "(MONTH)" and the gauge "(last month)".
- `R` (reload) no longer silently replaces the displayed data with the sample
  dataset when `data/stats.json` is missing or invalid: the previous dashboard
  is kept and the error is shown in the status bar.
- The terminal is now restored on any startup failure after raw mode is
  enabled (previously a failure could leave the terminal in raw mode).
- `Ctrl+C` now quits the app (raw mode swallows the usual SIGINT behaviour).

### Changed
- CI and release workflows now pin the Rust toolchain to **1.101.0** (was
  1.100), matching the local development toolchain again.
- Updated Rust dependencies: `ratatui` 0.29 → 0.30.2 and `crossterm` 0.28 →
  0.29, plus `calamine` 0.40 → 0.41 in the converter. No API changes were
  needed (`zip` 2 → 9 was already handled in a previous change).
- Bumped the Plumber action to v0.7.40 (workflow and `mise.toml` stay aligned).
- Dependabot now also tracks the `cargo` ecosystem, so crate updates are
  proposed automatically alongside the SHA-pinned GitHub Actions.
- `Dashboard::load_from` warns on stderr when a stats file holds anything
  other than 12 months (the dashboard is designed for a full year; the data
  is still loaded).
- An invalid `stats.json` found at startup is reported on stderr instead of
  silently degrading to the sample dataset (a missing file still silently
  uses the sample, per D-005).
- Replaced the Python converter (`tools/convert_linkedin.py`) with a Rust
  binary (`tools/convert_linkedin`, run with
  `cargo run -p convert-linkedin`, D-016). Same CLI, same keyword-driven
  column detection, same `stats.json` schema. XLSX support is now built in
  (`calamine`), no Python toolchain or optional `openpyxl` install is needed.

### Security
- The converter now rejects ZIP archives whose uncompressed size exceeds
  500 MB (zip bombs) and skips entries with unsafe (`../…`) paths.
- `stats.json` is written atomically (temporary file + rename), so an
  interrupted conversion can no longer leave a truncated file behind.
- A single undecodable CSV file is skipped with a warning instead of aborting
  the whole conversion.

## [0.1.0] — 2026-12-20

First release of BuzzTUI — a LinkedIn statistics TUI dashboard.

### Added
- Rust + Ratatui terminal dashboard for LinkedIn statistics.
- KPI cards: followers, impressions, profile views, reactions (last 30 days),
  each with a delta vs the previous month (▲ green / ▼ red).
- 12-month growth chart (new followers gained per month, bars).
- Sparklines for follower trend and engagement rate, plus an engagement gauge.
- Monthly breakdown table with a keyboard-selected month.
- Keyboard shortcuts: `←`/`→` (month), `R` (reload), `Q`/`Esc` (quit).
- Sample-dataset fallback when `data/stats.json` is missing or invalid.
- `tools/convert_linkedin.py`: converts a LinkedIn export (CSV/XLSX/ZIP) into
  `stats.json`; keyword-driven column detection, with a `--selftest` mode.
- Unit tests (Rust, `TestBackend`) and converter selftest (Python).
- `AGENTS.md` — guidance for AI coding agents and contributors.
- `docs/DECISIONS.md` — decision log (context/rationale for key choices).
- Commit & PR conventions (Conventional Commits) documented in `AGENTS.md`.
- `README.md` — TUI screenshot of the dashboard.
- CI/CD: GitHub Actions CI (fmt, clippy, test, build) and a Plumber security
  scan gated at 100/100, with a live score badge in the README.
- Release workflow building multi-platform binaries (Linux x86_64, macOS
  arm64/x86_64, Windows x86_64) attached to the GitHub release.

### Changed
- Migrated to Rust edition 2024 (D-014).
- CI and Plumber workflows pin every action by commit SHA (`actions/checkout`
  v7.0.1); the Rust toolchain is pinned via the runner-preinstalled rustup (D-012).

### Notes
- Entire project is in **English**; numbers use comma thousands separators.
- Crate/binary named `buzztui`; the TUI header shows "BuzzTUI".
- Data is offline: LinkedIn has no simple public API, so stats come from a manual
  data export (see `docs/DECISIONS.md`, D-001).