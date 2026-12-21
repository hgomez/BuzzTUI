## Overview

**BuzzTUI v0.1.0** is a TUI application built with **Rust + Ratatui** that displays LinkedIn statistics over **12 months**. It runs entirely offline:

1. reading a JSON file via `serde` ;
2. converting a LinkedIn CSV/XLSX/ZIP export into JSON ;
3. falling back to a demonstration dataset if the file is missing or invalid.

The project is well structured, uses **Rust edition 2024**, and includes detailed decision documentation and a robust CI pipeline.

## Architecture

- **`src/main.rs`** : terminal initialization/restoration and the Crossterm event loop.
- **`src/data.rs`** : `Profile`, `MonthStats`, and `Dashboard` models, JSON loading, and sample data.
- **`src/app.rs`** : selected month, circular navigation, deltas, and reloading.
- **`src/ui.rs`** : interface divided into six sections — header, KPIs, growth chart, sparklines/gauge, monthly table, and status bar.
- **`tools/convert_linkedin.py`** : keyword-driven converter for LinkedIn exports; XLSX requires `openpyxl`.
- **`data/stats.json`** : 12 months of data, with consistent totals, growth, and engagement rates.
- **`.github/workflows/`** : Rust CI, multi-platform publishing, and Plumber analysis. Actions are pinned by SHA.

## Checks performed

- `cargo fmt --all --check` : **OK**
- `cargo clippy --all-targets --locked -- -D warnings` : **OK, no warnings**
- `cargo test --all-targets --locked` : **2 tests passed**
- `cargo build --release --locked` : **OK**
- `python3 tools/convert_linkedin.py --selftest` : **OK**, valid JSON and 12 months generated
- Git working tree : **clean**

## Issues identified

1. **Incorrect reloading with a custom file**  
   `src/app.rs:48` always reloads `data/stats.json` via `Dashboard::load_default()`. If the application was launched with `cargo run -- my-file.json`, pressing `R` therefore reloads a different file.

2. **JSON contract poorly validated**  
   `src/data.rs:56` only rejects an empty list. It does not enforce the **12 months**, their order, or label uniqueness, even though the UI explicitly displays “12 months”.

3. **“30 days” / calendar month inconsistency**  
   The converter aggregates by calendar `(year, month)`, while `src/ui.rs` displays “30D” and “last 30 days”. A calendar month does not necessarily correspond to a rolling 30-day window.

4. **Converter edge cases**  
   - Multiple follower/connection files each start from zero and can overwrite or distort cumulative values in `follower_months`.
   - A file containing a date and profile views, but neither impressions nor reactions, is ignored.
   - The ZIP archive is extracted into a temporary directory created with `mkdtemp`, without cleanup: extracted personal data may remain on disk.

5. **Silent fallback**  
   `Dashboard::load_default()` uses sample data without a warning. The user may think they are viewing their statistics when they are actually viewing fictional data.

6. **Limited test coverage**  
   The two Rust tests cover rendering and navigation. Tests are missing for JSON loading/validation, deltas, reloading, and converter edge cases. The Python self-test is not run by the current CI.

7. **Terminal restoration in case of error**  
   If initialization fails with `?` after `enable_raw_mode()` or `EnterAlternateScreen`, normal cleanup may be skipped; the panic hook only covers panics.

## Conclusion

In conclusion, **BuzzTUI is a solid, modular, and well-documented project**, with sound architectural choices and a security-hardened CI pipeline. The main priorities are to fix custom-file reloading, strengthen JSON validation and the converter, add the corresponding tests, and run the Python self-test in CI. No code changes were made.
