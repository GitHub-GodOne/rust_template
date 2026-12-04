use crate::features::records::{Fields, Row};
use eframe::egui::Ui;

#[derive(Default, Clone)]
pub struct RecordQuery {
    draft: Vec<String>,
    applied: Vec<String>,
    pub sort: Option<(usize, bool)>, // Column and ascending direction.
}

impl RecordQuery {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn apply(&mut self) {
        self.applied = self.draft.iter().map(|s| s.trim().to_lowercase()).collect();
    }
    pub fn matches(&self, row: &Row) -> bool {
        self.applied
            .iter()
            .zip(&row.values)
            .all(|(q, v)| q.is_empty() || v.to_lowercase().contains(q))
    }
    pub fn active(&self) -> bool {
        self.applied.iter().any(|s| !s.is_empty())
    }
    pub fn column_filter(&self, col: usize) -> &str {
        self.applied.get(col).map_or("", String::as_str)
    }
    pub fn draft_column(&mut self, col: usize) -> &mut String {
        if self.draft.len() <= col {
            self.draft.resize(col + 1, String::new());
        }
        &mut self.draft[col]
    }
    pub fn apply_column(&mut self, col: usize) {
        if self.applied.len() <= col {
            self.applied.resize(col + 1, String::new());
        }
        self.applied[col] = self.draft[col].trim().to_lowercase();
    }
    pub fn toggle_sort(&mut self, col: usize) {
        self.sort = match self.sort {
            Some((i, true)) if i == col => Some((col, false)),
            Some((i, false)) if i == col => None,
            _ => Some((col, true)),
        };
    }
    pub fn indices(&self, rows: &[Row]) -> Vec<usize> {
        let mut indices: Vec<_> = (0..rows.len())
            .filter(|&i| self.matches(&rows[i]))
            .collect();
        let Some((col, ascending)) = self.sort else {
            return indices;
        };
        let value = |i: usize| rows[i].values[col].trim();
        let mut present: Vec<_> = indices
            .iter()
            .copied()
            .filter(|&i| !matches!(value(i), "" | "—"))
            .collect();
        indices.retain(|&i| matches!(value(i), "" | "—"));
        if present.iter().all(|&i| value(i).parse::<i128>().is_ok()) {
            sort_keys(&mut present, ascending, |i| {
                value(i).parse::<i128>().unwrap()
            });
        } else if present
            .iter()
            .all(|&i| value(i).parse::<f64>().is_ok_and(f64::is_finite))
        {
            present.sort_by(|&a, &b| {
                let order = value(a)
                    .parse::<f64>()
                    .unwrap()
                    .total_cmp(&value(b).parse::<f64>().unwrap());
                if ascending { order } else { order.reverse() }
            });
        } else {
            sort_keys(&mut present, ascending, |i| value(i).to_lowercase());
        }
        present.extend(indices);
        present
    }
    pub fn fields(&mut self, ui: &mut Ui, fields: Fields) -> bool {
        desktop_theme::native_form::query_inputs(ui, fields, &mut self.draft)
    }
}
fn sort_keys<T: Ord>(indices: &mut [usize], ascending: bool, key: impl Fn(usize) -> T) {
    if ascending {
        indices.sort_by_cached_key(|&i| key(i));
    } else {
        indices.sort_by_cached_key(|&i| std::cmp::Reverse(key(i)));
    }
}
