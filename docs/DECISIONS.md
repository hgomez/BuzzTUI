# Decision Log

This document records the key technical and product decisions made while
building **BuzzTUI**, with their context and rationale. It exists so the code's
shape can be understood without re-deriving every choice. Entries are listed in
the order the decisions were made.

Format per entry: **ID — Title** · Status · Context · Decision · Consequences.

---

## D-001 — Offline data via a local JSON file

**Status:** accepted

**Context:** LinkedIn does not offer a simple public API for personal
statistics (followers, impressions, profile views, reactions). A "live"
integration would require OAuth, scraping, or unofficial APIs — all fragile,
rate-limited, or non-compliant.

**Decision:** The app stays fully offline. It reads a JSON file
(`data/stats.json`) and falls back to a built-in sample dataset when the file is
missing or invalid. Real data comes from a LinkedIn data export
(*Settings & privacy → Get a copy of your data*) converted by the bundled
converter (see D-004, D-016).

**Consequences:** No network code, no secrets, no auth. Users must export their
data manually. The JSON schema is the contract between the converter and the app.

---

## D-002 — Whole project in English

**Status:** accepted

**Context:** The project was first built with French UI labels, comments and
docs. The owner decided the project should be in English.

**Decision:** All user-facing and developer-facing text is English: UI labels,
code comments, README, CLI help, error messages. Month labels use English
abbreviations (`Jan`, `Feb`, …). Numbers use comma thousands separators (en-US).

**Consequences:** `data/stats.json` labels and the converter's `EN_MONTHS` are
English. Unit tests assert English strings (e.g. `FOLLOWERS`, `BuzzTUI`).

---

## D-003 — Adapt to the Ratatui 0.29 API

**Status:** accepted

**Context:** Ratatui 0.29 changed several widget constructors and style APIs
compared to older examples/tutorials, causing ~12 compile errors initially.

**Decision / rules:**
- Widgets (`BarChart`, `Sparkline`, `Gauge`) are built with `Default::default()`
  plus fluent setters (`.data()`, `.style()`, `.ratio()`, `.gauge_style()`), not
  `::new()`.
- Use `Margin::new(rows, cols)`; `Margin::horizontal(n)` does not exist.
- `render(f, app: &mut App)` takes `&mut App` because `render_stateful_widget`
  requires `&mut TableState`.
- `TableState` lives in `App` and is persisted across renders.
- Use `row_highlight_style`, not the deprecated `highlight_style`.
- Compute `block.inner(area)` before `f.render_widget(block, area)` to avoid a
  borrow-after-move.

**Consequences:** These rules are codified in `AGENTS.md` and enforced by
`cargo clippy` + the unit tests.

---

## D-004 — Keyword-driven export converter

**Status:** accepted

**Context:** LinkedIn CSV/XLSX export layouts vary between accounts and over
time; fixed column positions are brittle.

**Decision:** The converter detects columns by keyword (date, impressions,
reactions, comments, clicks, profile view) rather than by position. It accepts
a ZIP archive or a folder, parses ~10 date formats plus unix timestamps, and
aggregates posts month-by-month. Follower totals come from a
followers/connections file with dates when present, otherwise from
`--followers N`.

**Consequences / limits:**
- "Profile views" are rarely present in exports → the column stays 0 unless a
  matching field exists.
- Follower history is optional; without it the total is flat (`--followers`).
- XLSX requires `openpyxl` (`pip install openpyxl`); CSV works with stdlib only.
- `--selftest` generates a synthetic export and validates the output schema.

*Update (D-016):* the converter is now the Rust binary `convert-linkedin`;
XLSX is supported natively (`calamine`), with the same keyword-driven approach.

---

## D-005 — Sample-data fallback

**Status:** accepted

**Context:** The app must run out-of-the-box without any user data.

**Decision:** `Dashboard::sample()` produces a deterministic 12-month dataset
(steady growth) used when `data/stats.json` is absent/invalid or a CLI path fails
to load.

**Consequences:** `cargo run` always shows something meaningful; the unit tests
use the sample dataset.

*Update:* an invalid (but present) `stats.json` is now reported on stderr at
startup instead of degrading silently, and an explicit reload (`R`) is strict:
it keeps the previous dashboard and shows the error in the status bar rather
than falling back to the sample dataset.

---

## D-006 — Testing strategy

**Status:** accepted

**Decision:** Three layers of verification:
1. Rust unit tests in `src/ui.rs` using `TestBackend` (render without panic,
   navigation wrap-around).
2. Converter `--selftest` (schema + JSON validity).
3. End-to-end manual checks via `tmux` (capture the real TUI output).

**Consequences:** `cargo test --workspace`, `cargo clippy` and
`cargo run -p convert-linkedin -- --selftest` are the gate for any change.

---

## D-007 — Rename LinkedINTUI → BuzzTUI

**Status:** accepted

**Context:** The project was renamed to a more general brand.

**Decision:** Crate/binary `buzztui`, TUI header `BuzzTUI`, README title, and the
project folder `GitHub/BuzzTUI`. The converter keeps its `convert_linkedin` name
and its LinkedIn references because the data source is still LinkedIn.

**Consequences:** The build artifact is `target/release/buzztui`. The old folder
path is gone; the project must be reopened at the new path.

---

## D-008 — UI layout and color scheme

**Status:** accepted

**Decision:** Six vertical zones — header, KPI cards, bar chart (new followers /
month), sparklines + engagement gauge, monthly table, status bar. Accent color
`Cyan` (`ACCENT`), muted `DarkGray` (`MUTED`). Keyboard: `←/→` change month,
`R` reload, `Q`/`Esc` quit.

**Consequences:** Layout constants live in `src/ui.rs`; the status bar shows the
selected month on the right.

---

## D-009 — GitHub Actions CI for Rust

**Status:** accepted

**Context:** The project should be verified automatically on every push/PR so
formatting, lint and tests stay green across platforms.

**Decision:** Add `.github/workflows/ci.yml` running, on an `ubuntu-latest` +
`macos-latest` matrix: `cargo fmt --all --check`, `cargo clippy --all-targets
--locked -- -D warnings`, `cargo test --all-targets --locked`, and
`cargo build --release --locked`. Uses `dtolnay/rust-toolchain` (with rustfmt
+ clippy) and `Swatinem/rust-cache` for dependency caching — both pinned to
commit SHAs (see D-010). *(The toolchain action was later dropped — see D-012.)*

**Consequences:**
- The fmt check is strict: run `cargo fmt` locally before the first push.
- `--locked` keeps `Cargo.lock` in sync with `Cargo.toml`.
- Branch trigger covers `main` and `master`; adjust if the default branch differs.

---

## D-010 — Pin GitHub Actions to commit SHAs

**Status:** accepted

**Context:** Mutable tag references (`@v4`, `@stable`, `@v2`) can be moved or
compromised, silently changing the code CI runs — a supply-chain risk. GitHub's
own security guidance recommends pinning third-party actions to a full commit
SHA.

**Decision:** Every `uses:` in `.github/workflows/ci.yml` references a full
40-character commit SHA, with the corresponding version in a trailing comment:

- `actions/checkout@11d5960a326750d5838078e36cf38b85af677262` (v4.4.0)
- `dtolnay/rust-toolchain@e3de266d830a87de7ef0d2a8fd0427848d6e58f1` (stable —
  later dropped, see D-012)
- `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0` (v2.9.3)

SHAs were resolved live from the GitHub API (tag → commit; annotated tags were
dereferenced).

**Consequences:**
- Action updates no longer flow automatically through tags. Dependabot
  (`.github/dependabot.yml`, `github-actions` ecosystem, weekly) opens PRs to
  bump the pinned SHAs.
- When updating manually: resolve the new tag's commit SHA via the GitHub API
  and keep the trailing version comment in sync.

---

## D-011 — CI supply-chain hardening (Plumber)

**Status:** accepted

**Context:** `plumber analyze` (CI/CD security scanner) flagged the CI: two
third-party actions below the trusted-owner / ≥20000★ policy (ISSUE-713), an
unprotected `main` branch (ISSUE-501), `actions/checkout` persisting the token
in `.git/config` (ISSUE-307), and an over-scoped `GITHUB_TOKEN`.

**Decision:**
- `.plumber.yaml` is an overlay (`extends: plumber:default`) that trusts
  `Swatinem/rust-cache` and `dtolnay/rust-toolchain` by exact `owner/repo` —
  both widely adopted and SHA-pinned (D-010) — via `trustedGithubActions` with
  `includePlumberDefaults: true` so the curated orgs are kept.
- Branch protection on `main`: require the CI status checks, block force-push
  and branch deletion, enforce for admins, but **no** required pull-request
  reviews (solo maintainer keeps the direct-push workflow).
- `actions/checkout` sets `persist-credentials: false`; the workflow declares a
  least-privilege `permissions: contents: read`.

**Consequences:** Plumber score 97/100; all HIGH/CRIT findings resolved. The
remaining LOW, unverified item is `dtolnay/rust-toolchain` fetching `sh.rustup`
(at runtime, no checksum) — inherent to that action. Reaching 100/100 would
require vendoring the action or running the job in a pinned Rust container.
*(Superseded in part by D-012: 100/100 reached via a third way — the
runner-preinstalled rustup.)*

---

## D-012 — Drop dtolnay/rust-toolchain; use the runner-preinstalled rustup

**Status:** accepted

**Context:** After D-011, `plumber analyze` still scored 97/100: the remaining
LOW (ISSUE-714) is `dtolnay/rust-toolchain` fetching `rustup-init` at runtime
from the mutable `sh.rustup.rs` source with no checksum — a SHA pin on the
action cannot reach it. D-011 listed vendoring the action or a pinned Rust
container as the ways to 100/100; the RustyTrade-TUI repository showed a
simpler third way.

**Decision:** Remove `dtolnay/rust-toolchain` from `.github/workflows/ci.yml`.
Every GitHub-hosted runner image (Ubuntu 24.04/26.04, macOS 15/26) ships
rustup and Rust preinstalled, so the job pins the toolchain directly:

```yaml
rustup toolchain install 1.100 --profile minimal --component rustfmt,clippy
rustup default 1.100
```

`actions/checkout` and `Swatinem/rust-cache` remain (SHA-pinned, D-010);
`dtolnay/rust-toolchain` is dropped from `.plumber.yaml`
`trustedGithubActions`.

**Consequences:** Plumber score 100/100 (gate passes). CI no longer runs a
third-party installer; the toolchain version is pinned in the workflow and
matches the local toolchain (rustc 1.100.x). Same approach as RustyTrade-TUI.

---

## D-013 — Run the Plumber scan in CI (gate + badge)

**Status:** accepted

**Context:** After D-012 the score is 100/100 locally, but nothing enforces it:
a future workflow edit could silently drop it. RustyTrade-TUI gates its score
in CI with the official `getplumber/plumber` action.

**Decision:** Add `.github/workflows/plumber.yml` running the official
`getplumber/plumber` action (SHA-pinned, v0.7.39 — the same version `mise.toml`
pins locally):
- `min-points: 100` — any finding fails the job. Stricter than RustyTrade-TUI's
  90-point gate: this repository enforces a perfect score.
- `score-push: true` — publishes the live badge (embedded in the README);
  needs `id-token: write` (OIDC). SARIF upload to Code Scanning needs
  `security-events: write`. Both are job-level, on top of the workflow-wide
  `contents: read`.
- `getplumber/plumber` added to `trustedGithubActions` in `.plumber.yaml` (it
  sits below the default 20k★ floor; the action verifies its binary against
  checksums + a SLSA build-provenance attestation, so it passes the
  mutable-remote-code controls).

**Consequences:** Every push/PR is gated at 100/100. Dependabot (D-010) bumps
the pin; when updating manually, resolve the release tag's commit SHA via the
GitHub API and keep the trailing version comment in sync.

---

## D-014 — Migrate to Rust edition 2024

**Status:** accepted

**Context:** The crate was on edition 2021. Edition 2024 (stabilized in Rust
1.85) brings let-chains, a revised rustfmt import style and other refinements;
the toolchain already in use (Rust 1.100, pinned in CI) supports it.

**Decision:** Set `edition = "2024"` in `Cargo.toml`. Two knock-on effects were
handled:
- The event loop in `src/main.rs` was collapsed into a let-chain
  (`if poll && let Event::Key(key) = read()? && kind == Press`) to satisfy
  `clippy::collapsible_if`, which edition 2024 now flags. Behaviour is
  identical — same short-circuiting, `key` bound and reused.
- `cargo fmt` re-sorted `use` statements per the edition 2024 style
  (`src/main.rs`, `src/ui.rs`); formatting only, no logic change.

**Consequences:** Edition 2024 requires Rust ≥ 1.85. No `rust-version` is
declared; the pinned CI toolchain (1.100) covers it. No user-facing change, so
`CHANGELOG.md` is untouched. The gate (`cargo fmt --check`, `cargo clippy -D
warnings`, `cargo test`) stays green.

---

## D-015 — Cut releases via a tag-triggered workflow using the gh CLI

**Status:** accepted

**Context:** The first release (v0.1.0) needed desktop binaries for the major
platforms. Two constraints shaped the approach: (1) the repository enforces a
perfect Plumber score (D-013), so a third-party release action would either drop
the score or require trusting it; (2) any workflow triggered by `tags: ["v*"]`
is flagged by Plumber's ISSUE-510 (`tagMustBeProtected`) unless tags are
protected.

**Decision:**
- `.github/workflows/release.yml` triggers on `push: tags: ["v*"]`. A `build`
  job compiles a 4-target matrix (Linux x86_64, macOS arm64, macOS x86_64,
  Windows x86_64) using the runner-preinstalled rustup (D-012) plus
  `rustup target add <target>` — required for the cross-compiled macOS x86_64,
  a no-op for native targets — packages each artifact into `tar.gz`/`zip` with a
  SHA-256 checksum, and uploads them.
- A separate `release` job (`needs: build`, `permissions: contents: write`)
  downloads the artifacts and publishes with the **`gh` CLI** (`gh release
  create` + `gh release upload`), guarded by `gh release view` for idempotency
  and `--generate-notes`. No third-party release action is used, so the Plumber
  trusted-actions allowlist stays minimal and the score stays 100/100.
- A repository **ruleset "Protect all tags"** (target `tag`, ref `~ALL`, rules
  deletion / non_fast_forward / creation / update) satisfies ISSUE-510. The
  maintainer holds a bypass (`bypass_mode: always`) so tags can still be
  created — and, while fixing v0.1.0, force-updated.

**Consequences:** Pushing a `v*` tag builds and publishes the release
automatically. v0.1.0's first run failed on the macOS x86_64 cross-compile
(`E0463`, missing target std library); `rustup target add` fixed it and the tag
was re-pushed. Releases ship plain `tar.gz`/`zip` + checksums (no `.deb`/`.rpm`
— BuzzTUI has no native-TLS/OpenSSL dependency, unlike RustyTrade-TUI).

---

## D-016 — Port the converter from Python to Rust

**Status:** accepted

**Context:** The converter was a Python 3 script (`tools/convert_linkedin.py`),
requiring a Python interpreter and, for XLSX exports, an optional `openpyxl`
install. Maintaining two toolchains for one purpose added setup friction, and
review of the script surfaced robustness gaps: non-atomic `stats.json` writes,
no zip-bomb guard, and a hard abort of the whole conversion when a single CSV
file was undecodable.

**Decision:** Replace the script with a Rust binary in
`tools/convert_linkedin` (workspace member, run with
`cargo run -p convert-linkedin`). The CLI (`--out`, `--name`, `--headline`,
`--followers`, `--selftest`), the keyword-driven column detection and the
`stats.json` schema are unchanged, so user workflows are untouched.
Dependencies: `csv`, `calamine` (XLSX built in — no optional install), `zip`,
`serde`/`serde_json`. Improvements over the Python version:
- ZIP extraction enforces a 500 MB uncompressed-size limit (zip bombs) and
  skips entries with unsafe (`../…`) paths (`enclosed_name`).
- `stats.json` is written atomically (temporary file + rename).
- An undecodable CSV is skipped with a warning instead of aborting.
- The temporary extraction directory is removed on exit (the Python version
  leaked it).

**Consequences:** One toolchain end-to-end; CI lint/test/build now run with
`--workspace`. The old `tools/convert_linkedin.py` is removed. The JSON schema
contract above is unchanged; the converter defines its own mirror structs
(`convert.rs`) kept in sync by the conversion tests.

---

## D-017 — Follower history from several export files

**Status:** accepted

**Context:** A review of the converter (NemoChonk-Nano analysis) noted that
with several follower/connection files in one export, each stream was made
cumulative independently and the last file processed silently overwrote the
others — distorting the follower history. Summing the streams is not an
option either: a person listed in both a Followers and a Connections file
would be counted twice.

**Decision:** Each follower/connection file is kept as a separate dated
stream. The stream with the most dated entries wins; the others are ignored
with a warning. The sort is stable over the (already sorted) file order, so
the result is deterministic. Additionally, a file that carries profile-view
data but no impressions/reactions column is skipped with a warning instead of
silently.

**Consequences:** Follower history is predictable regardless of how many
follower files the export contains; redundant or partial files cannot corrupt
the totals. The chosen file is reported on stderr when several exist.

---

## Known limitations (not decisions, but worth tracking)

- No LinkedIn public API → data must be exported manually.
- Profile views often missing from exports.
- Follower history only available if the export includes dated followers.