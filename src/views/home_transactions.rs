use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const KEY: &str = "home_transactions";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HomeTransactions {
    pub menus: Vec<String>,
}

impl HomeTransactions {
    pub fn valid(&self) -> bool {
        let mut seen = HashSet::new();
        self.menus.iter().all(|key| {
            !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                && seen.insert(key)
        })
    }
}
