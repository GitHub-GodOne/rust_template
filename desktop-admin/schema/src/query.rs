use anyhow::{Context, Result};
use serde_json::Value;

/// Page envelopes, ordinary arrays and single-object queries share the same row projection.
pub struct QueryRows<'a> {
    pub items: &'a [Value],
    pub server_total: Option<usize>,
}

impl<'a> QueryRows<'a> {
    pub fn parse(data: &'a Value) -> Result<Self> {
        if let Some(items) = data.as_array() {
            return Ok(Self {
                items,
                server_total: None,
            });
        }
        let object = data.as_object().context("查询接口的 data 应为对象或数组")?;
        if let Some(items) = object.get("items") {
            let items = items.as_array().context("分页响应的 items 应为数组")?;
            let total = data["total"].as_u64().context("分页响应缺少有效的 total")?;
            return Ok(Self {
                items,
                server_total: Some(usize::try_from(total)?),
            });
        }
        Ok(Self {
            items: std::slice::from_ref(data),
            server_total: None,
        })
    }
}
