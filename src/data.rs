//! Data model: profile + 12 months of monthly statistics.
//! Data is loaded from a JSON file (`data/stats.json`), with a sample
//! dataset as a fallback.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// LinkedIn profile shown in the header.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub headline: String,
}

/// One month of statistics (calendar-month values for the flows).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthStats {
    /// Short month label, e.g. "Jan".
    pub label: String,
    /// Total followers at the end of the month.
    pub total_followers: u64,
    /// New followers gained during the month.
    pub new_followers: u64,
    /// Post impressions.
    pub impressions: u64,
    /// Profile views.
    pub profile_views: u64,
    /// Reactions (likes, comments, shares…).
    pub reactions: u64,
    /// Engagement rate in percent (reactions / impressions).
    pub engagement_rate: f64,
}

/// The full dashboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dashboard {
    pub profile: Profile,
    pub months: Vec<MonthStats>,
}

/// Path of the default stats file, relative to the working directory.
pub const DEFAULT_DATA_PATH: &str = "data/stats.json";

impl Dashboard {
    /// Loads `data/stats.json` if it exists, otherwise generates sample data.
    ///
    /// A missing file is the normal sample-data path (D-005); a file that
    /// exists but cannot be read or parsed is warned about on stderr, so a
    /// corrupted `stats.json` never degrades to sample data silently.
    pub fn load_default() -> Self {
        match Self::load_from(DEFAULT_DATA_PATH) {
            Ok(dashboard) => dashboard,
            Err(e) => {
                if Path::new(DEFAULT_DATA_PATH).exists() {
                    eprintln!("[warning] {e} — using sample data.");
                }
                Self::sample()
            }
        }
    }

    /// Loads a specific JSON file (path passed as a CLI argument).
    pub fn load_from(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        let dashboard: Dashboard = serde_json::from_str(&raw)
            .map_err(|e| format!("invalid JSON in {}: {}", path.display(), e))?;
        if dashboard.months.is_empty() {
            return Err(format!("{} contains no months", path.display()));
        }
        if dashboard.months.len() != 12 {
            eprintln!(
                "[warning] {}: expected 12 months, found {} — the dashboard is \
                 designed for a full year",
                path.display(),
                dashboard.months.len()
            );
        }
        Ok(dashboard)
    }

    /// Deterministic sample dataset (12 months, steady growth).
    pub fn sample() -> Self {
        let labels = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let growth = [18u64, 25, 32, 28, 41, 55, 38, 47, 62, 71, 58, 84];

        let mut total: u64 = 842;
        let months = labels
            .iter()
            .zip(growth.iter())
            .enumerate()
            .map(|(i, (label, new_followers))| {
                total += new_followers;
                let impressions = 12_000 + total * 12 + ((i as u64 * 37) % 11) * 850;
                let profile_views = 120 + total / 8 + ((i as u64 * 17) % 9) * 12;
                let rate = 0.018 + ((i * 13) % 7) as f64 * 0.0025;
                let reactions = (impressions as f64 * rate) as u64;
                MonthStats {
                    label: label.to_string(),
                    total_followers: total,
                    new_followers: *new_followers,
                    impressions,
                    profile_views,
                    reactions,
                    engagement_rate: (rate * 100.0 * 10.0).round() / 10.0,
                }
            })
            .collect();

        Dashboard {
            profile: Profile {
                name: "Henri".to_string(),
                headline: "Rust developer · Open source".to_string(),
            },
            months,
        }
    }

    /// Latest month (= statistics for the last calendar month).
    pub fn latest(&self) -> Option<&MonthStats> {
        self.months.last()
    }

    /// Previous month (used to compute deltas).
    pub fn previous(&self) -> Option<&MonthStats> {
        self.months
            .len()
            .checked_sub(2)
            .and_then(|i| self.months.get(i))
    }
}
