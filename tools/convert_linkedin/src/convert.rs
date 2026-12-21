//! Core conversion: monthly aggregates + follower history → `stats.json`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::parse::{parse_date, parse_int};
use crate::readers::{classify_headers, read_csv_rows, read_xlsx_rows};

/// English month labels, index = month - 1.
const EN_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One monthly entry of the output — the exact schema the Rust app
/// (`src/data.rs`) deserializes.
#[derive(Debug, Clone, Serialize)]
pub struct MonthOut {
    pub label: String,
    pub total_followers: u64,
    pub new_followers: u64,
    pub impressions: u64,
    pub profile_views: u64,
    pub reactions: u64,
    pub engagement_rate: f64,
}

/// Profile shown in the dashboard header.
#[derive(Debug, Clone, Serialize)]
pub struct ProfileOut {
    pub name: String,
    pub headline: String,
}

/// Conversion result: the full `stats.json` payload.
#[derive(Debug, Clone, Serialize)]
pub struct Output {
    pub profile: ProfileOut,
    pub months: Vec<MonthOut>,
}

/// Monthly metric accumulator. Comments and clicks are aggregated by LinkedIn
/// exports but intentionally not exported to `stats.json`.
#[derive(Debug, Default, Clone, Copy)]
struct Acc {
    impressions: i64,
    reactions: i64,
    views: i64,
}

/// One dated follower stream per follower/connection file: (file name,
/// number of dated entries, counts per month).
struct FollowerStream {
    name: String,
    total: i64,
    counts: BTreeMap<(i32, u32), i64>,
}

/// Converts an unpacked LinkedIn export at `root` into the dashboard payload.
///
/// `followers_arg` is the current follower total used when the export carries
/// no follower history (same meaning as `--followers`).
pub fn convert(
    root: &Path,
    followers_arg: Option<i64>,
    name: &str,
    headline: &str,
) -> Result<Output, String> {
    // Monthly aggregates: {(year, month): metrics}.
    let mut monthly: BTreeMap<(i32, u32), Acc> = BTreeMap::new();
    // Follower history candidates: one dated stream per follower/connection
    // file. Streams are not summed (a person listed in both a Followers and a
    // Connections file must not be counted twice); the richest one wins.
    let mut follower_files: Vec<FollowerStream> = Vec::new();
    let mut post_files_seen = 0usize;

    for path in iter_data_files(root) {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let is_follower_file = file_name.contains("follower") || file_name.contains("connection");

        let table = if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
        {
            read_csv_rows(&path)
        } else {
            read_xlsx_rows(&path)
        };
        let Some(table) = table else { continue };
        let roles = classify_headers(&table.header);
        let Some(date_idx) = roles.get("date").copied() else {
            continue;
        };

        // --- Follower/connection file with a date → monthly total ---
        if is_follower_file {
            let mut counts: BTreeMap<(i32, u32), i64> = BTreeMap::new();
            for row in &table.rows {
                let Some(raw) = row.get(date_idx) else {
                    continue;
                };
                if let Some(ym) = parse_date(raw) {
                    *counts.entry(ym).or_insert(0) += 1;
                }
            }
            let total: i64 = counts.values().sum();
            follower_files.push(FollowerStream {
                name: file_name,
                total,
                counts,
            });
            continue;
        }

        // --- Posts/shares file with metrics → monthly aggregate ---
        if roles.contains_key("impressions") || roles.contains_key("reactions") {
            post_files_seen += 1;
            for row in &table.rows {
                let Some(raw) = row.get(date_idx) else {
                    continue;
                };
                let Some(ym) = parse_date(raw) else { continue };
                let acc = monthly.entry(ym).or_default();
                acc.impressions += cell_value(&roles, row, "impressions");
                acc.reactions += cell_value(&roles, row, "reactions");
                acc.views += cell_value(&roles, row, "views");
            }
        } else if roles.contains_key("views") {
            // Real data would be dropped silently: say so.
            eprintln!(
                "  [warning] {}: has profile-view data but no impressions/reactions — file skipped",
                path.display()
            );
        }
    }

    if post_files_seen == 0 {
        eprintln!("  [warning] no posts file with impressions/reactions detected.");
    }

    // --- Resolve the follower history: richest dated stream wins ---
    // Streams are never summed: a person present in both a Followers and a
    // Connections file must not be counted twice.
    let mut follower_months: BTreeMap<(i32, u32), i64> = BTreeMap::new();
    // Stable sort: ties keep the (sorted) file order, so the result is
    // deterministic.
    follower_files.sort_by_key(|stream| std::cmp::Reverse(stream.total));
    if let Some(chosen) = follower_files.first() {
        for ignored in follower_files.iter().skip(1) {
            eprintln!(
                "  [warning] multiple follower/connection files — using {}, ignoring {}",
                chosen.name, ignored.name
            );
        }
        // Cumulative: total followers at the end of each month.
        let mut running = 0i64;
        for (ym, count) in &chosen.counts {
            running += count;
            follower_months.insert(*ym, running);
        }
    }

    // --- Determine the 12-month window ---
    let all_months: BTreeSet<(i32, u32)> = monthly
        .keys()
        .chain(follower_months.keys())
        .copied()
        .collect();
    let Some(&(end_year, end_month)) = all_months.last() else {
        return Err(
            "No usable data found. Check that the export contains posts files \
             (impressions/reactions) or follower files with dates."
                .to_string(),
        );
    };
    let mut window: Vec<(i32, u32)> = Vec::with_capacity(12);
    let (mut year, mut month) = (end_year, end_month);
    for _ in 0..12 {
        window.push((year, month));
        if month == 1 {
            month = 12;
            year -= 1;
        } else {
            month -= 1;
        }
    }
    window.reverse();

    // --- Cumulative follower history (if a followers/connections file with
    // dates exists) ---
    let have_follower_history = !follower_months.is_empty();
    let cumulative_at = |ym: (i32, u32)| -> i64 {
        follower_months
            .range(..=ym)
            .next_back()
            .map_or(0, |(_, value)| *value)
    };
    let month_before = |ym: (i32, u32)| {
        if ym.1 == 1 {
            (ym.0 - 1, 12)
        } else {
            (ym.0, ym.1 - 1)
        }
    };

    if !have_follower_history && followers_arg.is_none() {
        eprintln!(
            "  [warning] no follower history in the export and --followers not \
             provided: follower total set to 0. Provide --followers N or edit \
             stats.json."
        );
    }
    let base = followers_arg.unwrap_or(0);

    // --- Build the 12 monthly entries ---
    let mut months_out = Vec::with_capacity(window.len());
    for ym in window {
        let acc = monthly.get(&ym).copied().unwrap_or_default();
        let (total, new_followers) = if have_follower_history {
            let total = cumulative_at(ym);
            (total, (total - cumulative_at(month_before(ym))).max(0))
        } else {
            (base, 0)
        };

        let engagement = if acc.impressions > 0 {
            round1(acc.reactions as f64 / acc.impressions as f64 * 100.0)
        } else {
            0.0
        };

        months_out.push(MonthOut {
            label: EN_MONTHS[ym.1 as usize - 1].to_string(),
            total_followers: total.max(0) as u64,
            new_followers: new_followers.max(0) as u64,
            impressions: acc.impressions.max(0) as u64,
            profile_views: acc.views.max(0) as u64,
            reactions: acc.reactions.max(0) as u64,
            engagement_rate: engagement,
        });
    }

    Ok(Output {
        profile: ProfileOut {
            name: name.to_string(),
            headline: headline.to_string(),
        },
        months: months_out,
    })
}

/// Value of a role's column in `row` (0 when the column is missing or the row
/// is too short).
fn cell_value(roles: &HashMap<&'static str, usize>, row: &csv::StringRecord, role: &str) -> i64 {
    roles
        .get(role)
        .and_then(|&idx| row.get(idx))
        .map_or(0, parse_int)
}

/// Recursively collects all `.csv` / `.xlsx` files under `root`, sorted for a
/// deterministic conversion order.
fn iter_data_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect_files(root, &mut found);
    found.sort();
    found
}

fn collect_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, found);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some(ext) if ext.eq_ignore_ascii_case("csv") || ext.eq_ignore_ascii_case("xlsx")
        ) {
            found.push(path);
        }
    }
}

/// Rounds to one decimal, like the previous Python `round(x, 1)`.
fn round1(value: f64) -> f64 {
    (value * 10.0).round_ties_even() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TempDir;
    use crate::selftest::write_fixture;

    #[test]
    fn converts_synthetic_export() {
        let temp = TempDir::new().expect("temp dir");
        write_fixture(temp.path()).expect("fixture");
        let out = convert(temp.path(), None, "SelfTest", "Synthetic data").expect("convert");

        assert_eq!(out.months.len(), 12);
        assert_eq!(out.months[0].label, "Jan");
        assert_eq!(out.months[11].label, "Dec");

        // 25 followers per month → cumulative totals 25, 50, … 300.
        let totals: Vec<u64> = out.months.iter().map(|m| m.total_followers).collect();
        let expected: Vec<u64> = (25u64..=300).step_by(25).collect();
        assert_eq!(totals, expected);
        assert!(out.months.iter().all(|m| m.new_followers == 25));

        // Last month (Dec 2024): posts 33, 34, 35 of the fixture.
        let last = &out.months[11];
        assert_eq!(last.impressions, 15_240);
        assert_eq!(last.reactions, 762);
        assert!((last.engagement_rate - 5.0).abs() < 1e-9);
    }

    #[test]
    fn falls_back_to_followers_argument_without_history() {
        let temp = TempDir::new().expect("temp dir");
        let posts = temp.path().join("Posts");
        fs::create_dir_all(&posts).expect("mkdir");
        fs::write(
            posts.join("Shares.csv"),
            "Date,Impressions,Reactions\n2025-03-05,100,4\n2025-02-01,50,1\n",
        )
        .expect("write csv");

        let out = convert(temp.path(), Some(1401), "T", "H").expect("convert");
        assert_eq!(out.months.len(), 12);
        // Window: Apr 2024 … Mar 2025 (newest data month = Mar 2025).
        assert_eq!(out.months[11].label, "Mar");
        assert_eq!(out.months[11].impressions, 100);
        assert_eq!(out.months[10].label, "Feb");
        assert_eq!(out.months[10].impressions, 50);
        assert!(
            out.months
                .iter()
                .all(|m| m.total_followers == 1401 && m.new_followers == 0)
        );
    }

    #[test]
    fn errors_on_empty_export() {
        let temp = TempDir::new().expect("temp dir");
        assert!(convert(temp.path(), None, "T", "H").is_err());
    }

    #[test]
    fn multiple_follower_files_pick_the_richest() {
        let temp = TempDir::new().expect("temp dir");
        let dir = temp.path();

        // 300 dated follows → wins over the 12-entry file below.
        let main_dir = dir.join("Connections");
        fs::create_dir_all(&main_dir).expect("mkdir");
        let mut lines = vec!["First Name,Last Name,Followed On".to_string()];
        for i in 0..300u32 {
            let month = i / 25 + 1;
            lines.push(format!("User{i},Test,2024-{month:02}-10"));
        }
        fs::write(main_dir.join("Followers.csv"), lines.join("\n") + "\n").expect("write");

        // 12 dated follows in a second follower file — must be ignored, not
        // summed (that would double-count people present in both files).
        let mut extra = vec!["First Name,Last Name,Connected On".to_string()];
        for month in 1..=12u32 {
            extra.push(format!("Other,Test,2024-{month:02}-05"));
        }
        fs::write(dir.join("connections_backup.csv"), extra.join("\n") + "\n").expect("write");

        let posts = dir.join("Posts");
        fs::create_dir_all(&posts).expect("mkdir");
        fs::write(
            posts.join("Shares.csv"),
            "Date,Impressions\n2024-12-01,500\n",
        )
        .expect("write");

        let out = convert(dir, None, "T", "H").expect("convert");
        // Totals come from Followers.csv only: 25, 50, … 300.
        let totals: Vec<u64> = out.months.iter().map(|m| m.total_followers).collect();
        let expected: Vec<u64> = (25u64..=300).step_by(25).collect();
        assert_eq!(totals, expected);
    }

    #[test]
    fn views_only_file_is_skipped_without_aborting() {
        let temp = TempDir::new().expect("temp dir");
        let dir = temp.path();
        fs::write(
            dir.join("Profile Views.csv"),
            "Date,Profile Views\n2024-05-05,9\n",
        )
        .expect("write");
        fs::write(
            dir.join("Shares.csv"),
            "Date,Impressions,Reactions\n2024-05-05,100,4\n",
        )
        .expect("write");

        let out = convert(dir, Some(10), "T", "H").expect("convert");
        assert_eq!(out.months.len(), 12);
        // The views-only file contributes nothing (profile views stay 0).
        assert!(out.months.iter().all(|m| m.profile_views == 0));
        assert_eq!(out.months[11].impressions, 100); // May 2024
    }
}
