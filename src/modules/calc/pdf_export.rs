use crate::modules::calc::model::{CalcModel, CellPos, CellValue, CellStyle, Alignment};
use cairo::{PdfSurface, Context as CairoContext};
use pangocairo::{Context as PangoContext, functions as pangocairo_functions};
use pango::{FontDescription, Layout, Alignment as PangoAlignment, WrapMode, AttrList, Attribute, Weight, Style};
use glib::Value;
use std::path::Path;
use std::sync::Arc;
use anyhow::Result;

/// Page size in points (1 point = 1/72 inch)
const PAGE_WIDTH_PT: f64 = 841.89;  // A4 landscape width
const PAGE_HEIGHT_PT: f64 = 595.28; // A4 landscape height
const MARGIN_PT: f64 = 36.0;        // 0.5 inch margins
const DEFAULT_COL_WIDTH_PT: f64 = 72.0;  // ~1 inch default column width
const DEFAULT_ROW_HEIGHT_PT: f64 = 18.0; // ~14pt row height
const HEADER_HEIGHT_PT: f64 = 24.0;      // Column/row header height
const HEADER_WIDTH_PT: f64 = 48.0;       // Row header width

/// Calc PDF Exporter - uses Cairo + PangoCairo to render spreadsheet to PDF
pub struct CalcPdfExporter {
    model: Arc<CalcModel>,
    surface: PdfSurface,
    cairo_context: CairoContext,
    pango_context: PangoContext,
    current_page: u32,
    sheet_index: usize,
}

impl CalcPdfExporter {
    /// Create a new PDF exporter for the given model and output path
    pub fn new(model: Arc<CalcModel>, output_path: &Path, sheet_index: usize) -> Result<Self> {
        // Create PDF surface (landscape for spreadsheets)
        let surface = PdfSurface::new(PAGE_WIDTH_PT, PAGE_HEIGHT_PT, output_path)
            .map_err(|e| anyhow::anyhow!("Failed to create PDF surface: {}", e))?;

        // Create Cairo context
        let cairo_context = CairoContext::new(&surface)
            .map_err(|e| anyhow::anyhow!("Failed to create Cairo context: {}", e))?;

        // Create Pango context from Cairo context
        let pango_context = pangocairo_functions::create_context(&cairo_context)
            .map_err(|e| anyhow::anyhow!("Failed to create Pango context: {}", e))?;

        Ok(Self {
            model,
            surface,
            cairo_context,
            pango_context,
            current_page: 1,
            sheet_index,
        })
    }

    /// Export the document to PDF
    pub fn export(&mut self) -> Result<()> {
        self.render_sheet()?;
        self.surface.finish()
            .map_err(|e| anyhow::anyhow!("Failed to finish PDF surface: {}", e))?;
        Ok(())
    }

    /// Render the active sheet
    fn render_sheet(&mut self) -> Result<()> {
        let sheets = self.model.sheets();
        if self.sheet_index >= sheets.len() {
            return Ok(());
        }
        let sheet = &sheets[self.sheet_index];

        // Get used range
        let (start_pos, end_pos) = sheet.used_range();

        // Calculate column widths
        let col_widths = self.calculate_col_widths(sheet, start_pos.col, end_pos.col);

        // Render pages (handle pagination for large sheets)
        self.render_pages(sheet, start_pos, end_pos, &col_widths)?;

        Ok(())
    }

    /// Calculate column widths for the used range
    fn calculate_col_widths(&self, sheet: &crate::modules::calc::model::Sheet, start_col: u32, end_col: u32) -> Vec<f64> {
        let col_widths_map = sheet.col_widths.read();
        let mut widths = Vec::new();

        for col in start_col..=end_col {
            let width = col_widths_map.get(&col).copied().unwrap_or(DEFAULT_COL_WIDTH_PT);
            widths.push(width.max(20.0).min(500.0)); // Clamp to reasonable range
        }

        widths
    }

    /// Render the sheet across multiple pages if needed
    fn render_pages(&mut self, sheet: &crate::modules::calc::model::Sheet, start_pos: CellPos, end_pos: CellPos, col_widths: &[f64]) -> Result<()> {
        let total_content_width: f64 = col_widths.iter().sum();
        let available_width = PAGE_WIDTH_PT - 2.0 * MARGIN_PT - HEADER_WIDTH_PT;

        // If content fits on one page width-wise, render normally
        if total_content_width <= available_width {
            self.render_page_range(sheet, start_pos, end_pos, 0, col_widths.len(), col_widths, 0)?;
        } else {
            // Need horizontal pagination - split columns across pages
            let mut col_start = 0;
            while col_start < col_widths.len() {
                let mut col_end = col_start;
                let mut width_sum = 0.0;

                while col_end < col_widths.len() && width_sum + col_widths[col_end] <= available_width {
                    width_sum += col_widths[col_end];
                    col_end += 1;
                }

                // Ensure at least one column per page
                if col_end == col_start {
                    col_end = col_start + 1;
                }

                self.render_page_range(sheet, start_pos, end_pos, col_start, col_end, col_widths, col_start)?;
                col_start = col_end;
            }
        }

        Ok(())
    }

    /// Render a specific range of columns on a page (or multiple pages vertically)
    fn render_page_range(&mut self, sheet: &crate::modules::calc::model::Sheet, start_pos: CellPos, end_pos: CellPos, col_start: usize, col_end: usize, col_widths: &[f64], col_offset: usize) -> Result<()> {
        let page_cols = col_end - col_start;
        let available_height = PAGE_HEIGHT_PT - 2.0 * MARGIN_PT - HEADER_HEIGHT_PT;

        // Calculate row heights
        let row_heights_map = sheet.row_heights.read();
        let mut row_heights = Vec::new();
        for row in start_pos.row..=end_pos.row {
            let height = row_heights_map.get(&row).copied().unwrap_or(DEFAULT_ROW_HEIGHT_PT);
            row_heights.push(height.max(12.0).min(200.0));
        }

        let rows_per_page = (available_height / DEFAULT_ROW_HEIGHT_PT).floor() as usize;
        let rows_per_page = rows_per_page.max(1).min(row_heights.len());

        // If fits vertically, render single page
        let total_height: f64 = row_heights.iter().sum();
        if total_height <= available_height {
            self.render_single_page(sheet, start_pos, end_pos, col_start, col_end, col_widths, col_offset, 0, row_heights.len(), &row_heights)?;
        } else {
            // Vertical pagination
            let mut row_start = 0;
            while row_start < row_heights.len() {
                let mut row_end = row_start;
                let mut height_sum = 0.0;

                while row_end < row_heights.len() && height_sum + row_heights[row_end] <= available_height {
                    height_sum += row_heights[row_end];
                    row_end += 1;
                }

                if row_end == row_start {
                    row_end = row_start + 1;
                }

                self.render_single_page(sheet, start_pos, end_pos, col_start, col_end, col_widths, col_offset, row_start, row_end, &row_heights)?;
                row_start = row_end;
            }
        }

        Ok(())
    }

    /// Render a single page with given row/column ranges
    fn render_single_page(&mut self, sheet: &crate::modules\calc\model::Sheet, start_pos: CellPos, end_pos: CellPos, col_start: usize, col_end: usize, col_widths: &[f64], col_offset: usize, row_start: usize, row_end: usize, row_heights: &[f64]) -> Result<()> {
        if self.current_page > 1 {
            self.surface.show_page();
        }
        self.current_page += 1;

        self.cairo_context.save()?;
        self.cairo_context.translate(MARGIN_PT, MARGIN_PT);

        // Draw grid background
        self.draw_page_background(col_start, col_end, col_widths, col_offset, row_start, row_end, row_heights)?;

        // Draw column headers
        self.draw_column_headers(sheet, col_start, col_end, col_widths, col_offset)?;

        // Draw row headers and cells
        self.draw_rows_and_cells(sheet, start_pos, end_pos, col_start, col_end, col_widths, col_offset, row_start, row_end, row_heights)?;

        // Draw page number
        self.draw_page_number()?;

        self.cairo_context.restore()?;
        Ok(())
    }

    /// Draw page background with grid lines
    fn draw_page_background(&self, col_start: usize, col_end: usize, col_widths: &[f64], col_offset: usize, row_start: usize, row_end: usize, row_heights: &[f64]) -> Result<()> {
        let total_width: f64 = col_widths[col_start..col_end].iter().sum();
        let total_height: f64 = row_heights[row_start..row_end].iter().sum();

        // Draw outer border
        self.cairo_context.set_source_rgb(0.0, 0.0, 0.0);
        self.cairo_context.set_line_width(1.0);
        self.cairo_context.rectangle(0.0, 0.0, HEADER_WIDTH_PT + total_width, HEADER_HEIGHT_PT + total_height);
        self.cairo_context.stroke()?;

        // Draw column header background
        self.cairo_context.set_source_rgb(0.9, 0.9, 0.9);
        self.cairo_context.rectangle(HEADER_WIDTH_PT, 0.0, total_width, HEADER_HEIGHT_PT);
        self.cairo_context.fill()?;

        // Draw row header background
        self.cairo_context.rectangle(0.0, HEADER_HEIGHT_PT, HEADER_WIDTH_PT, total_height);
        self.cairo_context.fill()?;

        // Draw top-left corner
        self.cairo_context.rectangle(0.0, 0.0, HEADER_WIDTH_PT, HEADER_HEIGHT_PT);
        self.cairo_context.fill()?;

        // Draw vertical grid lines
        self.cairo_context.set_source_rgba(0.7, 0.7, 0.7, 0.5);
        self.cairo_context.set_line_width(0.5);

        let mut x = HEADER_WIDTH_PT;
        for i in col_start..col_end {
            x += col_widths[i];
            self.cairo_context.move_to(x, 0.0);
            self.cairo_context.line_to(x, HEADER_HEIGHT_PT + total_height);
        }

        // Draw horizontal grid lines
        let mut y = HEADER_HEIGHT_PT;
        for i in row_start..row_end {
            y += row_heights[i];
            self.cairo_context.move_to(0.0, y);
            self.cairo_context.line_to(HEADER_WIDTH_PT + total_width, y);
        }

        self.cairo_context.stroke()?;
        Ok(())
    }

    /// Draw column headers (A, B, C...)
    fn draw_column_headers(&self, sheet: &crate::modules\calc\model::Sheet, col_start: usize, col_end: usize, col_widths: &[f64], col_offset: usize) -> Result<()> {
        let layout = Layout::new(&self.pango_context);
        let desc = FontDescription::new();
        desc.set_family("Sans");
        desc.set_weight(Weight::Bold);
        desc.set_size(10 * pango::SCALE);
        layout.set_font_description(Some(&desc));
        layout.set_alignment(PangoAlignment::Center);

        let mut x = HEADER_WIDTH_PT;
        for i in col_start..col_end {
            let col_idx = col_offset + i;
            let header_text = CellPos::new(col_idx, 0).to_a1();
            layout.set_text(&header_text);

            let width = col_widths[i];
            layout.set_width((width * pango::SCALE as f64) as i32);
            layout.set_wrap(WrapMode::WordChar);

            self.cairo_context.save()?;
            self.cairo_context.translate(x + width / 2.0, HEADER_HEIGHT_PT / 2.0);
            self.cairo_context.move_to(-width / 2.0, -HEADER_HEIGHT_PT / 4.0);
            pangocairo_functions::show_layout(&self.cairo_context, &layout);
            self.cairo_context.restore()?;

            x += width;
        }
        Ok(())
    }

    /// Draw row headers and cells
    fn draw_rows_and_cells(&mut self, sheet: &crate::modules::calc::model::Sheet, start_pos: CellPos, end_pos: CellPos, col_start: usize, col_end: usize, col_widths: &[f64], col_offset: usize, row_start: usize, row_end: usize, row_heights: &[f64]) -> Result<()> {
        let layout = Layout::new(&self.pango_context);

        let mut y = HEADER_HEIGHT_PT;
        for (row_rel, row_idx) in (row_start..row_end).enumerate() {
            let actual_row = start_pos.row + row_idx;
            let row_height = row_heights[row_idx];

            // Draw row header (1, 2, 3...)
            let row_header_text = (actual_row + 1).to_string();
            self.draw_cell_text(&layout, 0.0, y, HEADER_WIDTH_PT, row_height, &row_header_text, PangoAlignment::Center, true, &CellStyle::default())?;

            // Draw cells in this row
            let mut x = HEADER_WIDTH_PT;
            for col_rel in col_start..col_end {
                let actual_col = col_offset + col_rel;
                let pos = CellPos::new(actual_col, actual_row);

                if actual_col <= end_pos.col && actual_row <= end_pos.row {
                    let cell = sheet.get_cell(pos);
                    let display_value = if cell.value.is_formula() {
                        cell.computed_value.as_ref().unwrap_or(&cell.value)
                    } else {
                        &cell.value
                    };

                    let alignment = match cell.style.alignment {
                        Alignment::Left => PangoAlignment::Left,
                        Alignment::Center => PangoAlignment::Center,
                        Alignment::Right => PangoAlignment::Right,
                    };

                    let is_bold = cell.style.bold;
                    let font_size = (cell.style.font_size as f64 * pango::SCALE as f64) as i32;

                    self.draw_cell_text(&layout, x, y, col_widths[col_rel], row_height, &display_value.as_text(), alignment, is_bold, &cell.style)?;
                }
                x += col_widths[col_rel];
            }
            y += row_height;
        }
        Ok(())
    }

    /// Draw text in a cell with styling
    fn draw_cell_text(&self, layout: &Layout, x: f64, y: f64, width: f64, height: f64, text: &str, alignment: PangoAlignment, bold: bool, style: &CellStyle) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }

        let desc = FontDescription::new();
        desc.set_family(&style.font_family);
        desc.set_weight(if bold { Weight::Bold } else { Weight::Normal });
        desc.set_style(if style.italic { Style::Italic } else { Style::Normal });
        desc.set_size((style.font_size as f64 * pango::SCALE as f64).round() as i32);
        layout.set_font_description(Some(&desc));
        layout.set_alignment(alignment);
        layout.set_width((width * pango::SCALE as f64 - 8.0).max(1.0) as i32); // Padding
        layout.set_wrap(WrapMode::WordChar);
        layout.set_text(text);

        // Apply colors
        let attr_list = AttrList::new();
        if let Some(color) = &style.text_color {
            if let Some((r, g, b)) = self.parse_color(color) {
                attr_list.insert(Attribute::new_foreground(r, g, b, 0, text.len() as u32));
            }
        }
        if let Some(color) = &style.bg_color {
            // Background handled by cell fill
        }
        if !attr_list.is_empty() {
            layout.set_attributes(Some(&attr_list));
        }

        self.cairo_context.save()?;

        // Draw cell background
        if let Some(bg_color) = &style.bg_color {
            if let Some((r, g, b)) = self.parse_color(bg_color) {
                self.cairo_context.set_source_rgb(r as f64 / 65535.0, g as f64 / 65535.0, b as f64 / 65535.0);
                self.cairo_context.rectangle(x + 1.0, y + 1.0, width - 2.0, height - 2.0);
                self.cairo_context.fill()?;
            }
        }

        // Calculate text position for vertical centering
        let (_, text_height) = layout.size();
        let text_y = y + (height - text_height as f64 / pango::SCALE as f64) / 2.0;

        self.cairo_context.translate(x + 4.0, text_y); // 4pt left padding
        pangocairo_functions::show_layout(&self.cairo_context, &layout);
        self.cairo_context.restore()?;

        Ok(())
    }

    /// Draw page number at bottom
    fn draw_page_number(&self) -> Result<()> {
        let layout = Layout::new(&self.pango_context);
        let desc = FontDescription::new();
        desc.set_family("Sans");
        desc.set_size(8 * pango::SCALE);
        layout.set_font_description(Some(&desc));
        layout.set_text(&format!("Page {}", self.current_page - 1));

        let available_width = PAGE_WIDTH_PT - 2.0 * MARGIN_PT;
        self.cairo_context.save()?;
        self.cairo_context.translate(MARGIN_PT + available_width / 2.0, PAGE_HEIGHT_PT - MARGIN_PT / 2.0);
        pangocairo_functions::show_layout(&self.cairo_context, &layout);
        self.cairo_context.restore()?;
        Ok(())
    }

    /// Parse CSS color string to RGB (0-65535)
    fn parse_color(&self, color: &str) -> Option<(u16, u16, u16)> {
        if color.starts_with('#') {
            let hex = &color[1..];
            if hex.len() == 6 {
                let r = u16::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u16::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u16::from_str_radix(&hex[4..6], 16).ok()?;
                return Some((r * 257, g * 257, b * 257));
            }
        }
        match color.to_lowercase().as_str() {
            "black" => Some((0, 0, 0)),
            "white" => Some((65535, 65535, 65535)),
            "red" => Some((65535, 0, 0)),
            "green" => Some((0, 65535, 0)),
            "blue" => Some((0, 0, 65535)),
            "gray" | "grey" => Some((32896, 32896, 32896)),
            _ => None,
        }
    }
}

/// Public API function to export CalcModel to PDF
pub fn export_calc_to_pdf(model: Arc<CalcModel>, output_path: &Path, sheet_index: usize) -> Result<()> {
    let mut exporter = CalcPdfExporter::new(model, output_path, sheet_index)?;
    exporter.export()
}

/// Export all sheets to a multi-page PDF
pub fn export_calc_all_sheets_to_pdf(model: Arc<CalcModel>, output_path: &Path) -> Result<()> {
    let sheet_count = model.sheet_count();
    // For now, export first sheet; multi-sheet PDF would need page concatenation
    export_calc_to_pdf(model, output_path, 0)
}
