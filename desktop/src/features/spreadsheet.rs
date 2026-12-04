use super::records::{Fields, Records};
use anyhow::{Context, Result, ensure};
use rust_xlsxwriter::{Format, Workbook};
use std::path::Path;
use tempfile::NamedTempFile;

pub fn write(path: &Path, fields: Fields, data: &Records, indices: &[usize]) -> Result<()> {
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = NamedTempFile::new_in(folder).context("无法在目标目录创建导出文件")?;
    let mut book = Workbook::new();
    let header = Format::new().set_bold().set_background_color("#D6EBF7");
    // Excel reserves one of its 1,048,576 rows for this sheet's column names.
    const SHEET_ROWS: usize = 1_048_575;
    for sheet_number in 0..indices.len().div_ceil(SHEET_ROWS).max(1) {
        let sheet = book.add_worksheet_with_constant_memory()?;
        sheet.set_name(format!("查询结果 {}", sheet_number + 1))?;
        sheet.set_freeze_panes(1, 0)?;
        for (col, (_, label)) in fields.iter().enumerate() {
            sheet.write_string_with_format(0, col as u16, *label, &header)?;
            sheet.set_column_width(col as u16, 22.)?;
        }
        let begin = sheet_number * SHEET_ROWS;
        let slice = &indices[begin..(begin + SHEET_ROWS).min(indices.len())];
        for (n, &idx) in slice.iter().enumerate() {
            let row = &data.rows[idx];
            for (col, value) in row.values.iter().enumerate() {
                let pos = n as u32 + 1;
                ensure!(
                    value.chars().count() <= 32767,
                    "第 {} 行的「{}」超过 Excel 单元格长度上限",
                    begin + n + 1,
                    fields[col].1
                );
                // Long identifiers and strings beginning with '=' must round-trip as text.
                if row.numeric[col]
                    && value.bytes().filter(u8::is_ascii_digit).count() <= 15
                    && let Ok(number) = value.parse::<f64>()
                {
                    sheet.write_number(pos, col as u16, number)?;
                } else {
                    sheet.write_string(pos, col as u16, value)?;
                }
            }
        }
        if !slice.is_empty() {
            sheet.autofilter(0, 0, slice.len() as u32, fields.len() as u16 - 1)?;
        }
    }
    book.save_to_writer(temporary.as_file_mut())
        .context("写入 Excel 工作簿失败")?;
    temporary.persist(path).with_context(|| {
        format!(
            "无法保存 {}，请检查目录权限并关闭已打开的文件",
            path.display()
        )
    })?;
    Ok(())
}
