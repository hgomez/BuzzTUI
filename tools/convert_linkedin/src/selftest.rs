//! `--selftest` mode: generate a synthetic LinkedIn export, convert it and
//! validate the output against the schema the Rust app expects.

use std::fs;
use std::path::Path;

use crate::TempDir;
use crate::convert::{self, convert};

/// Entry point for `--selftest`.
pub fn run() -> Result<(), String> {
    let temp = TempDir::new().map_err(|e| format!("cannot create temporary directory: {e}"))?;
    let root = temp.path();

    write_fixture(root).map_err(|e| format!("cannot write synthetic export: {e}"))?;
    println!(
        "[selftest] synthetic export generated in {}",
        root.display()
    );

    let dashboard = convert(root, None, "SelfTest", "Synthetic data")?;
    validate(&dashboard)?;
    Ok(())
}

/// Writes the synthetic export (posts + follower CSVs) used by `--selftest`
/// and the conversion tests.
pub fn write_fixture(root: &Path) -> std::io::Result<()> {
    // Fake posts file with metrics (typical "Shares" format):
    // 3 posts per month over 12 months (2024), growing metrics.
    let posts_dir = root.join("Posts");
    fs::create_dir_all(&posts_dir)?;
    let mut lines =
        vec!["Share Published,Commentary,Impressions,Clicks,Reactions,Comments".to_string()];
    for i in 0..36u32 {
        let month = i / 3 + 1; // 1..=12
        let day = (i % 3) * 7 + 3;
        let impressions = 1000 + i64::from(i) * 120;
        let reactions = 50 + i64::from(i) * 6;
        let comments = 5 + i64::from(i);
        let clicks = 30 + i64::from(i) * 2;
        lines.push(format!(
            "2024-{month:02}-{day:02} 00:00:00,Post {i},{impressions},{clicks},{reactions},{comments}"
        ));
    }
    fs::write(
        posts_dir.join("Status Updates.csv"),
        lines.join("\n") + "\n",
    )?;

    // Fake follower file with a follow date: 25 followers per month.
    let connections_dir = root.join("Connections");
    fs::create_dir_all(&connections_dir)?;
    let mut flines = vec!["First Name,Last Name,Followed On".to_string()];
    for i in 0..300u32 {
        let month = i / 25 + 1; // 1..=12
        flines.push(format!("User{i},Test,2024-{month:02}-10"));
    }
    fs::write(
        connections_dir.join("Followers.csv"),
        flines.join("\n") + "\n",
    )?;
    Ok(())
}

/// Validates the converted output against the `stats.json` contract.
fn validate(dashboard: &convert::Output) -> Result<(), String> {
    let months = &dashboard.months;
    if months.len() != 12 {
        return Err(format!("expected 12 months, got {}", months.len()));
    }

    // Schema: every entry must carry the seven expected fields, and the whole
    // payload must survive a JSON round-trip.
    const REQUIRED: [&str; 7] = [
        "label",
        "total_followers",
        "new_followers",
        "impressions",
        "profile_views",
        "reactions",
        "engagement_rate",
    ];
    for month in months {
        let entry = serde_json::to_value(month)
            .map_err(|e| format!("cannot serialize a month entry: {e}"))?;
        let Some(object) = entry.as_object() else {
            return Err("month entry is not a JSON object".to_string());
        };
        for key in REQUIRED {
            if !object.contains_key(key) {
                return Err(format!("missing field: {key}"));
            }
        }
    }
    serde_json::from_str::<serde_json::Value>(
        &serde_json::to_string_pretty(dashboard)
            .map_err(|e| format!("cannot serialize dashboard: {e}"))?,
    )
    .map_err(|e| format!("output is not valid JSON: {e}"))?;

    // Consistency: the follower total must grow (history present).
    let totals: Vec<u64> = months.iter().map(|m| m.total_followers).collect();
    if !totals.windows(2).all(|window| window[0] <= window[1]) {
        return Err("follower totals not increasing".to_string());
    }
    let Some(last) = totals.last().copied() else {
        return Err("expected 12 months, got 0".to_string());
    };
    if last == 0 {
        return Err("final follower total is zero".to_string());
    }

    println!("[selftest] OK — 12 months, valid schema, JSON serializable.");
    println!(
        "          followers {} → {} (+{}), last-month impressions {}.",
        totals[0],
        last,
        last - totals[0],
        months[months.len() - 1].impressions
    );
    Ok(())
}
