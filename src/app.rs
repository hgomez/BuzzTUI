//! Application state and interaction handling.

use std::path::{Path, PathBuf};

use ratatui::widgets::TableState;

use crate::data::{DEFAULT_DATA_PATH, Dashboard, MonthStats};

pub struct App {
    pub dashboard: Dashboard,
    /// File the dashboard was loaded from. `R` reloads this exact file: the
    /// default `data/stats.json`, or the path given on the command line.
    pub source_path: PathBuf,
    /// Index of the selected month (highlighted in the table).
    pub selected: usize,
    /// Selection state of the monthly table (persisted across renders).
    pub table_state: TableState,
    /// Last reload error, shown in the status bar. The previous dashboard
    /// stays displayed until a reload succeeds; `None` after a success.
    pub reload_error: Option<String>,
}

impl App {
    pub fn new(dashboard: Dashboard, source: Option<PathBuf>) -> Self {
        let selected = dashboard.months.len().saturating_sub(1);
        let mut table_state = TableState::default();
        table_state.select(Some(selected));
        Self {
            dashboard,
            source_path: source.unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_PATH)),
            selected,
            table_state,
            reload_error: None,
        }
    }

    /// Previous month (wraps around).
    pub fn previous_month(&mut self) {
        if self.dashboard.months.is_empty() {
            return;
        }
        self.selected = if self.selected == 0 {
            self.dashboard.months.len() - 1
        } else {
            self.selected - 1
        };
    }

    /// Next month (wraps around).
    pub fn next_month(&mut self) {
        if self.dashboard.months.is_empty() {
            return;
        }
        self.selected = (self.selected + 1) % self.dashboard.months.len();
    }

    /// Reloads the data from disk, from the file the dashboard was loaded
    /// from (see `source_path`).
    ///
    /// Unlike the initial load, an explicit reload is strict: if that file
    /// is missing or invalid, the previous dashboard is
    /// kept and the error is surfaced in the status bar instead of silently
    /// swapping real data for the sample dataset.
    pub fn reload(&mut self) {
        let path = self.source_path.clone();
        self.reload_from(&path);
    }

    /// Reloads from a specific path (injected so tests do not depend on the
    /// working directory).
    pub fn reload_from(&mut self, path: &Path) {
        match Dashboard::load_from(path) {
            Ok(dashboard) => {
                self.dashboard = dashboard;
                self.selected = self.dashboard.months.len().saturating_sub(1);
                self.reload_error = None;
            }
            Err(e) => {
                self.reload_error = Some(format!("reload failed — keeping previous data ({e})"));
            }
        }
    }

    pub fn selected_month(&self) -> Option<&MonthStats> {
        self.dashboard.months.get(self.selected)
    }

    /// Follower delta between month `i` and the previous month.
    pub fn follower_delta(&self, i: usize) -> Option<i64> {
        if i == 0 || i >= self.dashboard.months.len() {
            return None;
        }
        let current = self.dashboard.months[i].total_followers as i64;
        let previous = self.dashboard.months[i - 1].total_followers as i64;
        Some(current - previous)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const ONE_MONTH_JSON: &str = r#"{"profile":{"name":"T","headline":"H"},"months":[{"label":"Jan","total_followers":100,"new_followers":10,"impressions":1000,"profile_views":50,"reactions":20,"engagement_rate":2.0}]}"#;

    /// Fresh temporary directory per test (no shared state, cleaned up after).
    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .subsec_nanos();
        let dir =
            std::env::temp_dir().join(format!("buzztui-{}-{tag}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn reload_replaces_dashboard_on_success() {
        let dir = temp_dir("ok");
        let path = dir.join("stats.json");
        std::fs::write(&path, ONE_MONTH_JSON).expect("write json");

        let mut app = App::new(Dashboard::sample(), None);
        app.reload_error = Some("stale".to_string());
        app.reload_from(&path);

        assert_eq!(app.dashboard.profile.name, "T");
        assert_eq!(app.selected, 0);
        assert_eq!(app.reload_error, None);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn reload_keeps_previous_dashboard_on_error() {
        let dir = temp_dir("bad");
        let path = dir.join("stats.json");
        std::fs::write(&path, "not json").expect("write json");

        let mut app = App::new(Dashboard::sample(), None);
        app.reload_from(&path);

        // The sample dashboard is still fully there.
        assert_eq!(app.dashboard.profile.name, "Henri");
        assert_eq!(app.dashboard.months.len(), 12);
        // …and the failure is visible in the status bar.
        let error = app.reload_error.clone().expect("error set");
        assert!(error.contains("reload failed"));
        assert!(error.contains("invalid JSON"));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn reload_missing_file_is_an_error_not_a_fallback() {
        let dir = temp_dir("missing");
        let mut app = App::new(Dashboard::sample(), None);
        app.reload_from(&dir.join("absent.json"));
        assert!(app.reload_error.is_some());
        assert_eq!(app.dashboard.profile.name, "Henri");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn reload_uses_the_source_path_given_at_construction() {
        let dir = temp_dir("source");
        let path = dir.join("stats.json");
        std::fs::write(&path, ONE_MONTH_JSON).expect("write json");

        let mut app = App::new(Dashboard::sample(), Some(path.clone()));
        assert_eq!(app.source_path, path);
        app.reload();
        assert_eq!(app.dashboard.profile.name, "T");
        assert_eq!(app.reload_error, None);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn follower_delta_is_none_for_first_and_out_of_range() {
        let app = App::new(Dashboard::sample(), None);
        assert_eq!(app.follower_delta(0), None);
        assert_eq!(app.follower_delta(12), None);
        // Sample data: 842 + growth[i-1] cumulative totals.
        let months = &app.dashboard.months;
        let expected = months[1].total_followers as i64 - months[0].total_followers as i64;
        assert_eq!(app.follower_delta(1), Some(expected));
    }
}
