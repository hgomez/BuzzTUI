#!/usr/bin/env python3
"""
convert_linkedin.py — converts a LinkedIn export (CSV/XLSX) into a stats.json
for BuzzTUI.

LinkedIn has no simple public API for statistics: the reliable route is
"Settings & privacy → Get a copy of your data", which produces a ZIP archive.
CSV formats vary between accounts and over time, so this script is
*keyword-driven*: it detects columns by their name (impressions, reactions,
comments, clicks, date…) rather than by a fixed position.

Usage
-----
  # From a ZIP archive:
  python3 tools/convert_linkedin.py Data.zip --name "Henri" --out data/stats.json

  # From an already-unpacked folder:
  python3 tools/convert_linkedin.py ./my-export/ --followers 1401

  # Demo without real data (generates a fake export + verifies):
  python3 tools/convert_linkedin.py --selftest

Options
-------
  --out PATH        output JSON file (default: data/stats.json)
  --name NAME       name shown in the header
  --headline TEXT   profile subtitle
  --followers N     current follower total (used when the export has no
                    follower history)
  --selftest        generates a synthetic export, converts it and validates output

What the script can find in the export:
  * a "posts/shares" file (impressions, reactions, comments, clicks)
    → aggregated month by month.
  * a "followers/connections" file with a date → real follower total per month
    (growth computed automatically).
  * otherwise, follower total = --followers (flat) with a warning.
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import os
import re
import sys
import tempfile
import zipfile
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path

# English month labels, index = month - 1
EN_MONTHS = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun",
    "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
]

# Date formats seen in LinkedIn exports, tested in order.
DATE_FORMATS = [
    "%Y-%m-%d %H:%M:%S",
    "%Y-%m-%dT%H:%M:%S",
    "%Y-%m-%d %H:%M",
    "%Y-%m-%d",
    "%d/%m/%Y",
    "%m/%d/%Y",
    "%b %d, %Y",
    "%B %d, %Y",
    "%d %b %Y",
    "%d %B %Y",
]


# ---------------------------------------------------------------------------
# Column detection (by keyword, case-insensitive)
# ---------------------------------------------------------------------------

ROLE_KEYWORDS = {
    # "followed" / "connected" / "joined" cover "Followed On", "Connected On"…
    "date":        ["date", "time", "published", "timestamp", "created",
                    "started", "followed", "joined", "connected"],
    "impressions": ["impression"],
    "reactions":   ["reaction", "react", "like"],
    "comments":    ["comment"],
    "clicks":      ["click"],
    # Deliberately specific: generic "views" captures video views, not profile
    # views. We only keep the "profile view" column.
    "views":       ["profile view"],
}


def classify_headers(header: list[str]) -> dict[str, int]:
    """Return {role: column_index} for a given CSV header."""
    roles: dict[str, int] = {}
    lowered = [h.lower().strip() for h in header]
    for role, keywords in ROLE_KEYWORDS.items():
        for idx, name in enumerate(lowered):
            if role in roles:
                continue
            if any(kw in name for kw in keywords):
                # Avoid "views" capturing "impressions" etc.: take the first
                # most-specific match.
                roles[role] = idx
    return roles


def parse_date(raw: str) -> tuple[int, int] | None:
    """Parse a LinkedIn date cell → (year, month) or None."""
    if not raw:
        return None
    text = raw.strip()

    # Unix timestamp (10 or 13 digits)?
    if re.fullmatch(r"\d{10}", text):
        try:
            dt = datetime.fromtimestamp(int(text), tz=timezone.utc)
            return dt.year, dt.month
        except (ValueError, OSError):
            return None
    if re.fullmatch(r"\d{13}", text):
        try:
            dt = datetime.fromtimestamp(int(text) // 1000, tz=timezone.utc)
            return dt.year, dt.month
        except (ValueError, OSError):
            return None

    # Strip a possible trailing timezone ("... UTC", "... +00:00").
    cleaned = re.sub(r"\s+(UTC|GMT|[+-]\d{2}:?\d{2})$", "", text).strip()

    for fmt in DATE_FORMATS:
        try:
            dt = datetime.strptime(cleaned, fmt)
            return dt.year, dt.month
        except ValueError:
            continue
    return None


def parse_int(raw: str) -> int:
    """Parse an integer tolerant of spaces, decimal commas and empty values."""
    if not raw:
        return 0
    text = raw.strip().replace(" ", "").replace("\u00a0", "")
    if not text:
        return 0
    # Handles "1 234", "1,234.5", "1234"
    text = re.sub(r"[^\d.\-]", "", text)
    if not text or text in {"-", "."}:
        return 0
    try:
        return int(round(float(text)))
    except ValueError:
        return 0


# ---------------------------------------------------------------------------
# File reading (CSV, and XLSX if openpyxl is available)
# ---------------------------------------------------------------------------

def read_csv_rows(path: Path):
    """Yield (header, rows) for a CSV. Handles BOM and comma/semicolon delimiters."""
    with open(path, "r", encoding="utf-8-sig", newline="") as fh:
        sample = fh.read(4096)
        fh.seek(0)
        delim = ";" if ";" in sample and "," not in sample else ","
        reader = csv.reader(fh, delimiter=delim)
        rows = list(reader)
    if not rows:
        return None, []
    return rows[0], rows[1:]


def read_xlsx_rows(path: Path):
    """Yield (header, rows) for an XLSX. Requires openpyxl."""
    try:
        import openpyxl  # type: ignore
    except ImportError:
        print(f"  [skips] {path.name}: openpyxl missing (pip install openpyxl)",
              file=sys.stderr)
        return None, []
    wb = openpyxl.load_workbook(path, read_only=True, data_only=True)
    ws = wb.active
    rows = [[("" if c is None else str(c)) for c in row] for row in ws.iter_rows(values_only=True)]
    if not rows:
        return None, []
    return rows[0], rows[1:]


def iter_data_files(root: Path):
    """Recursively walk all .csv / .xlsx files under `root`."""
    for path in sorted(root.rglob("*")):
        if path.is_file() and path.suffix.lower() in {".csv", ".xlsx"}:
            yield path


# ---------------------------------------------------------------------------
# Main conversion
# ---------------------------------------------------------------------------

def convert(root: Path, followers_arg: int | None, name: str, headline: str) -> dict:
    # Monthly aggregates: { (year, month): {field: value} }
    monthly = defaultdict(lambda: {"impressions": 0, "reactions": 0,
                                   "comments": 0, "clicks": 0, "views": 0})
    # Follower history: cumulative count per month if a file allows it.
    follower_months: dict[tuple[int, int], int] = {}
    follower_files_seen = 0
    post_files_seen = 0

    for path in iter_data_files(root):
        lower = path.name.lower()
        is_follower_file = ("follower" in lower) or ("connection" in lower)

        if path.suffix.lower() == ".csv":
            header, rows = read_csv_rows(path)
        else:
            header, rows = read_xlsx_rows(path)
        if header is None:
            continue

        roles = classify_headers(header)

        # --- Follower/connection file with a date → monthly total ---
        if is_follower_file and "date" in roles:
            follower_files_seen += 1
            counts: dict[tuple[int, int], int] = defaultdict(int)
            for row in rows:
                if len(row) <= roles["date"]:
                    continue
                ym = parse_date(row[roles["date"]])
                if ym:
                    counts[ym] += 1
            # Cumulative: total followers at the end of each month.
            running = 0
            for ym in sorted(counts):
                running += counts[ym]
                follower_months[ym] = running
            continue

        # --- Posts/shares file with metrics → monthly aggregate ---
        if "date" in roles and ("impressions" in roles or "reactions" in roles):
            post_files_seen += 1
            for row in rows:
                if len(row) <= roles["date"]:
                    continue
                ym = parse_date(row[roles["date"]])
                if not ym:
                    continue

                def cell(role: str) -> int:
                    idx = roles.get(role)
                    if idx is None or idx >= len(row):
                        return 0
                    return parse_int(row[idx])

                acc = monthly[ym]
                acc["impressions"] += cell("impressions")
                acc["reactions"] += cell("reactions")
                acc["comments"] += cell("comments")
                acc["clicks"] += cell("clicks")
                acc["views"] += cell("views")

    if post_files_seen == 0:
        print("  [warning] no posts file with impressions/reactions detected.",
              file=sys.stderr)

    # --- Determine the 12-month window ---
    all_months = sorted(set(monthly) | set(follower_months))
    if not all_months:
        raise SystemExit(
            "No usable data found. Check that the export contains posts files "
            "(impressions/reactions) or follower files with dates."
        )
    end_year, end_month = all_months[-1]
    window: list[tuple[int, int]] = []
    y, m = end_year, end_month
    for _ in range(12):
        window.append((y, m))
        m -= 1
        if m == 0:
            m, y = 12, y - 1
    window.reverse()

    # --- Cumulative follower history (if a followers/connections file with dates exists) ---
    sorted_fm = sorted(follower_months.items())
    have_follower_history = bool(sorted_fm)

    def cumulative_at(ym):
        """Total followers accumulated up to (and including) month `ym`."""
        value = 0
        for fym, cum in sorted_fm:
            if fym <= ym:
                value = cum
            else:
                break
        return value

    def month_before(ym):
        y, m = ym
        return (y - 1, 12) if m == 1 else (y, m - 1)

    base = followers_arg or 0
    if not have_follower_history and followers_arg is None:
        print("  [warning] no follower history in the export and --followers not "
              "provided: follower total set to 0. Provide --followers N or edit "
              "stats.json.", file=sys.stderr)

    # --- Build the 12 monthly entries ---
    months_out = []
    for ym in window:
        acc = monthly.get(ym, {"impressions": 0, "reactions": 0,
                               "comments": 0, "clicks": 0, "views": 0})
        if have_follower_history:
            total = cumulative_at(ym)
            new_followers = max(0, total - cumulative_at(month_before(ym)))
        else:
            total = base
            new_followers = 0

        impressions = acc["impressions"]
        reactions = acc["reactions"]
        views = acc["views"]
        engagement = round(reactions / impressions * 100, 1) if impressions else 0.0

        months_out.append({
            "label": EN_MONTHS[ym[1] - 1],
            "total_followers": total,
            "new_followers": new_followers,
            "impressions": impressions,
            "profile_views": views,
            "reactions": reactions,
            "engagement_rate": engagement,
        })

    return {
        "profile": {"name": name, "headline": headline},
        "months": months_out,
    }


# ---------------------------------------------------------------------------
# --selftest mode: synthetic export + validation
# ---------------------------------------------------------------------------

def selftest() -> int:
    """Generate a fake LinkedIn export, convert it, and validate the output."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)

        # Fake posts file with metrics (typical "Shares" format).
        posts = root / "Posts" / "Status Updates.csv"
        posts.parent.mkdir(parents=True, exist_ok=True)
        lines = ["Share Published,Commentary,Impressions,Clicks,Reactions,Comments"]
        # 3 posts per month over 12 months (2024), growing metrics.
        for i in range(36):
            m = i // 3 + 1                 # 1..12
            day = (i % 3) * 7 + 3
            dt = datetime(2024, m, day)
            impressions = 1000 + i * 120
            reactions = 50 + i * 6
            comments = 5 + i
            clicks = 30 + i * 2
            lines.append(f"{dt:%Y-%m-%d %H:%M:%S},Post {i},{impressions},{clicks},{reactions},{comments}")
        posts.write_text("\n".join(lines) + "\n", encoding="utf-8")

        # Fake follower file with a follow date.
        followers = root / "Connections" / "Followers.csv"
        followers.parent.mkdir(parents=True, exist_ok=True)
        flines = ["First Name,Last Name,Followed On"]  # single element: CSV header
        for i in range(300):
            m = i // 25 + 1                # 1..12, 25 followers per month
            flines.append(f"User{i},Test,{datetime(2024, m, 10):%Y-%m-%d}")
        followers.write_text("\n".join(flines) + "\n", encoding="utf-8")

        print(f"[selftest] synthetic export generated in {tmp}")
        dashboard = convert(root, followers_arg=None, name="SelfTest",
                            headline="Synthetic data")

    # Validate the schema expected by the Rust app.
    months = dashboard["months"]
    assert len(months) == 12, f"expected 12 months, got {len(months)}"
    required = {"label", "total_followers", "new_followers", "impressions",
                "profile_views", "reactions", "engagement_rate"}
    for entry in months:
        missing = required - set(entry)
        assert not missing, f"missing fields: {missing}"
    # Consistency: the follower total must grow (history present).
    totals = [m["total_followers"] for m in months]
    assert totals == sorted(totals), "follower totals not increasing"
    assert totals[-1] > 0, "final follower total is zero"

    # JSON validity (round-trip).
    json.loads(json.dumps(dashboard))

    print("[selftest] OK — 12 months, valid schema, JSON serializable.")
    print(f"          followers {totals[0]} → {totals[-1]} "
          f"(+{totals[-1] - totals[0]}), "
          f"last-month impressions {months[-1]['impressions']}.")
    return 0


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def main() -> int:
    parser = argparse.ArgumentParser(
        description="Convert a LinkedIn export into a stats.json for BuzzTUI.",
    )
    parser.add_argument("source", nargs="?", help="a .zip archive or exported folder")
    parser.add_argument("--out", default="data/stats.json", help="output JSON file")
    parser.add_argument("--name", default="Henri", help="profile name")
    parser.add_argument("--headline", default="Rust developer · Open source",
                        help="profile subtitle")
    parser.add_argument("--followers", type=int, default=None,
                        help="current follower total (if no history in the export)")
    parser.add_argument("--selftest", action="store_true",
                        help="generate a synthetic export and validate the conversion")
    args = parser.parse_args()

    if args.selftest:
        return selftest()

    if not args.source:
        parser.error("provide a .zip archive or exported folder (or --selftest)")

    source = Path(args.source)
    if zipfile.is_zipfile(source):
        tmp = tempfile.mkdtemp(prefix="linkedin-export-")
        print(f"[info] extracting {source} → {tmp}")
        with zipfile.ZipFile(source) as zf:
            zf.extractall(tmp)
        root = Path(tmp)
    elif source.is_dir():
        root = source
    else:
        raise SystemExit(f"source not found: {source}")

    print(f"[info] analyzing {root} …")
    dashboard = convert(root, args.followers, args.name, args.headline)

    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(dashboard, indent=2, ensure_ascii=False) + "\n",
                   encoding="utf-8")
    print(f"[ok] {len(dashboard['months'])} months written to {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())