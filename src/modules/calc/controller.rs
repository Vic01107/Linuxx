use crate::modules::calc::model::{CalcModel, CellPos, CellValue, Cell, FormulaEngine};
use crate::modules::calc::view::CalcView;
use crate::modules::calc::pdf_export::export_calc_to_pdf;
use std::path::PathBuf;
use std::sync::Arc;

/// Calc controller
pub struct CalcController {
    model: Arc<CalcModel>,
    view: Option<Arc<CalcView>>,
    active_cell: CellPos,
}

impl CalcController {
    pub fn new(model: Arc<CalcModel>) -> Self {
        Self {
            model,
            view: None,
            active_cell: CellPos::new(0, 0),
        }
    }

    pub fn set_view(&mut self, view: Arc<CalcView>) {
        self.view = Some(view);
    }

    pub fn model(&self) -> &Arc<CalcModel> {
        &self.model
    }

    pub fn view(&self) -> Option<&Arc<CalcView>> {
        self.view.as_ref()
    }

    /// Called when user enters formula/value in formula bar
    pub fn on_formula_entered(&self, text: String) {
        let pos = self.active_cell;
        let sheet = self.model.active_sheet();

        // Use the model's set_cell_value which handles formula parsing
        self.model.set_cell_value(pos,
            if text.starts_with('=') {
                CellValue::Formula(text)
            } else if let Ok(num) = text.parse::<f64>() {
                CellValue::Number(num)
            } else if text.eq_ignore_ascii_case("true") {
                CellValue::Boolean(true)
            } else if text.eq_ignore_ascii_case("false") {
                CellValue::Boolean(false)
            } else {
                CellValue::Text(text)
            }
        );

        if let Some(view) = &self.view {
            view.refresh_grid();
            // Update formula bar with computed value
            let cell = sheet.get_cell(pos);
            let display_value = if cell.value.is_formula() {
                cell.computed_value.as_ref().unwrap_or(&cell.value)
            } else {
                &cell.value
            };
            view.update_formula_bar(pos, display_value);
        }
    }

    /// Set active cell
    pub fn set_active_cell(&self, pos: CellPos) {
        self.active_cell = pos;
        if let Some(view) = &self.view {
            view.set_active_cell(pos);
        }
    }

    /// Get active cell
    pub fn active_cell(&self) -> CellPos {
        self.active_cell
    }

    /// Handle cell click
    pub fn on_cell_clicked(&self, pos: CellPos) {
        self.set_active_cell(pos);
    }

    /// Set active sheet by index
    pub fn set_active_sheet(&self, index: usize) {
        self.model.set_active_sheet(index);
        if let Some(view) = &self.view {
            view.update_sheet_tabs();
            view.refresh_grid();
        }
    }

    /// Add new sheet
    pub fn add_sheet(&self) {
        let sheet_num = self.model.sheet_count() + 1;
        let name = format!("Sheet{}", sheet_num);
        self.model.add_sheet(name);
        if let Some(view) = &self.view {
            view.update_sheet_tabs();
        }
    }

    /// Insert a function (e.g., from AutoSum button)
    pub fn insert_function(&self, func_name: &str) {
        let pos = self.active_cell;
        // For AutoSum, try to guess range above or to the left
        let formula = match func_name {
            "SUM" => {
                // Simple heuristic: sum cells above in same column
                format!("=SUM({}:{})",
                    CellPos::new(pos.col, 0).to_a1(),
                    CellPos::new(pos.col, pos.row.saturating_sub(1)).to_a1()
                )
            }
            _ => format!("={}()", func_name),
        };
        self.on_formula_entered(formula);
    }

    /// Export to PDF
    pub fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        export_calc_to_pdf(self.model.clone(), &path, *self.model.active_sheet.read())
    }
}