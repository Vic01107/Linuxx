#[cfg(feature = "xlsx")]
use crate::modules::calc::model::{CalcModel, CellPos, CellValue, CellStyle, Alignment};
#[cfg(feature = "xlsx")]
use calamine::{Reader, Xlsx, open_workbook};
#[cfg(feature = "xlsx")]
use xlsxwriter::{Workbook, Format, FormatAlign, FormatBorder};
#[cfg(feature = "xlsx")]
use std::path::Path;
#[cfg(feature = "xlsx")]
use std::sync::Arc;
#[cfg(feature = "xlsx")]
use anyhow::Result;

#[cfg(feature = "xlsx")]
/// Import XLSX file into CalcModel
pub fn import_xlsx(path: &Path) -> Result<CalcModel> {
    let mut workbook: Xlsx<_> = open_workbook(path)?;
    let mut model = CalcModel::new();

    // Get first sheet
    let sheet_names = workbook.sheet_names().to_vec();
    if sheet_names.is_empty() {
        return Ok(model);
    }

    let sheet_name = &sheet_names[0];
    if let Some(Ok(range)) = workbook.worksheet_range(sheet_name) {
        for row in range.rows() {
            for (col_idx, cell) in row.iter().enumerate() {
                let pos = CellPos::new(col_idx as u32, range.start().0 as u32);
                let value = match cell {
                    calamine::Data::Empty => continue,
                    calamine::Data::String(s) => CellValue::Text(s.clone()),
                    calamine::Data::Float(f) => CellValue::Number(*f),
                    calamine::Data::Int(i) => CellValue::Number(*i as f64),
                    calamine::Data::Bool(b) => CellValue::Boolean(*b),
                    calamine::Data::DateTime(dt) => {
                        // Excel date to days since epoch
                        CellValue::Number(*dt)
                    }
                    calamine::Data::DateTimeIso(s) => CellValue::Text(s.clone()),
                    calamine::Data::DurationIso(s) => CellValue::Text(s.clone()),
                    calamine::Data::Error(e) => CellValue::Error(format!("{:?}", e)),
                };
                model.set_cell_value(pos, value);
            }
        }
    }

    *model.title.write() = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();
    *model.path.write() = Some(path.to_path_buf());
    *model.modified.write() = false;

    Ok(model)
}

#[cfg(feature = "xlsx")]
/// Export CalcModel to XLSX file
pub fn export_xlsx(model: &CalcModel, path: &Path, sheet_index: usize) -> Result<()> {
    let workbook = Workbook::new(path.to_str().unwrap())?;
    let mut sheet = workbook.add_worksheet(None)?;

    let sheets = model.sheets();
    if sheet_index >= sheets.len() {
        return Ok(());
    }
    let sheet_data = &sheets[sheet_index];

    // Get used range
    let (start_pos, end_pos) = sheet_data.used_range();

    // Create formats
    let header_format = create_header_format(&workbook)?;
    let number_format = create_number_format(&workbook)?;
    let text_format = create_text_format(&workbook)?;

    // Write column headers (A, B, C...)
    for col in start_pos.col..=end_pos.col {
        let col_letter = CellPos::new(col, 0).to_a1();
        sheet.write_string(0, col as u16, &col_letter, Some(&header_format))?;
    }

    // Write row headers and cells
    for row in start_pos.row..=end_pos.row {
        let row_num = row + 1; // 1-indexed for display
        sheet.write_number(row_num as u32, 0, row_num as f64, Some(&header_format))?;

        for col in start_pos.col..=end_pos.col {
            let pos = CellPos::new(col, row);
            let cell = sheet_data.get_cell(pos);
            let display_value = if cell.value.is_formula() {
                cell.computed_value.as_ref().unwrap_or(&cell.value)
            } else {
                &cell.value
            };

            match display_value {
                CellValue::Number(n) => {
                    sheet.write_number(row_num as u32, (col + 1) as u16, *n, Some(&number_format))?;
                }
                CellValue::Text(s) => {
                    sheet.write_string(row_num as u32, (col + 1) as u16, s, Some(&text_format))?;
                }
                CellValue::Boolean(b) => {
                    sheet.write_boolean(row_num as u32, (col + 1) as u16, *b)?;
                }
                CellValue::Error(e) => {
                    sheet.write_string(row_num as u32, (col + 1) as u16, e, Some(&text_format))?;
                }
                CellValue::Empty => {}
            }
        }
    }

    // Set column widths
    let col_widths = sheet_data.col_widths.read();
    for col in start_pos.col..=end_pos.col {
        let width = col_widths.get(&col).copied().unwrap_or(72.0);
        // Convert points to Excel width units (approximate)
        let excel_width = width / 7.0;
        sheet.set_column((col + 1) as u16, (col + 1) as u16, excel_width, None)?;
    }

    workbook.close()?;
    Ok(())
}

#[cfg(feature = "xlsx")]
fn create_header_format(workbook: &Workbook) -> Result<Format> {
    let mut format = workbook.add_format();
    format.set_bold();
    format.set_align(FormatAlign::Center);
    format.set_border(FormatBorder::Thin);
    format.set_bg_color(0xD9E2F3); // Light blue
    Ok(format)
}

#[cfg(feature = "xlsx")]
fn create_number_format(workbook: &Workbook) -> Result<Format> {
    let mut format = workbook.add_format();
    format.set_align(FormatAlign::Right);
    format.set_border(FormatBorder::Thin);
    format.set_num_format("0.00");
    Ok(format)
}

#[cfg(feature = "xlsx")]
fn create_text_format(workbook: &Workbook) -> Result<Format> {
    let mut format = workbook.add_format();
    format.set_align(FormatAlign::Left);
    format.set_border(FormatBorder::Thin);
    Ok(format)
}

#[cfg(not(feature = "xlsx"))]
pub fn import_xlsx(_path: &std::path::Path) -> anyhow::Result<crate::modules::calc::model::CalcModel> {
    Err(anyhow::anyhow!("XLSX support not compiled. Enable with --features xlsx"))
}

#[cfg(not(feature = "xlsx"))]
pub fn export_xlsx(_model: &crate::modules::calc::model::CalcModel, _path: &std::path::Path, _sheet_index: usize) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("XLSX support not compiled. Enable with --features xlsx"))
}
