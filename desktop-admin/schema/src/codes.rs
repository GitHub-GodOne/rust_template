use std::{collections::HashMap, sync::LazyLock};

static BUILTIN: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../frontend/src/app/transactionCodes.json"
    ))
    .expect("built-in transaction code registry")
});

pub fn builtin(key: &str) -> Option<&str> {
    BUILTIN.get(key).map(String::as_str)
}

/// Older custom pages have only a stable menu key. Keep their code independent of ordering.
pub fn default_code(key: &str) -> String {
    builtin(key).map_or_else(
        || {
            let hash = key.bytes().fold(2_166_136_261_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
            });
            (500_000 + hash % 500_000).to_string()
        },
        str::to_owned,
    )
}

pub fn reserved(code: &str) -> bool {
    BUILTIN.values().any(|value| value == code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Manifest, Page};
    #[test]
    fn legacy_and_custom_transaction_numbers() {
        assert_eq!(default_code("users"), "410201");
        assert_eq!(default_code("roles"), "410202");
        let mut custom = Page {
            key: "accounts".into(),
            endpoint: "admin/accounts".into(),
            ..Page::blank()
        };
        let old = serde_json::to_value(&custom).unwrap();
        assert!(old.get("transaction_code").is_none());
        assert_eq!(
            serde_json::from_value::<Page>(old).unwrap().code(),
            default_code("accounts")
        );
        let mut doc = Manifest::default();
        doc.validate().unwrap();
        custom.transaction_code = "410201".into();
        doc.pages.push(custom);
        assert!(doc.validate().is_err());
        doc.pages.last_mut().unwrap().transaction_code = "012345".into();
        doc.validate().unwrap();
        doc.pages.last_mut().unwrap().transaction_code = "12345".into();
        assert!(doc.validate().is_err());
    }
}
