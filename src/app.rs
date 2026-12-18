//! Application state and interaction handling.

use ratatui::widgets::TableState;

use crate::data::{Dashboard, MonthStats};

pub struct App {
    pub dashboard: Dashboard,
    /// Index of the selected month (highlighted in the table).
    pub selected: usize,
    /// Selection state of the monthly table (persisted across renders).
    pub table_state: TableState,
}

impl App {
    pub fn new(dashboard: Dashboard) -> Self {
        let selected = dashboard.months.len().saturating_sub(1);
        let mut table_state = TableState::default();
        table_state.select(Some(selected));
        Self {
            dashboard,
            selected,
            table_state,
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

    /// Reloads the data from disk.
    pub fn reload(&mut self) {
        self.dashboard = Dashboard::load_default();
        self.selected = self.dashboard.months.len().saturating_sub(1);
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
