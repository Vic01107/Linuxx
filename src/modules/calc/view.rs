use crate::modules::calc::controller::CalcController;
use crate::modules::calc::model::{Cell, CellPos, CellValue};
use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation, ScrolledWindow, Grid, Label, Entry, Button, Toolbar, ToolButton, Separator, EventControllerKey};
use gdk4::{ModifierType, Key};
use std::sync::Arc;

/// Calc view - spreadsheet grid interface with formula bar
pub struct CalcView {
    container: GtkBox,
    grid: Grid,
    controller: Option<Arc<CalcController>>,
    // State
    visible_rows: u32,
    visible_cols: u32,
    start_row: u32,
    start_col: u32,
    // Widgets
    formula_bar: Entry,
    cell_ref_label: Label,
    sheet_tabs: GtkBox,
    cell_labels: std::collections::HashMap<CellPos, Label>,
    active_cell: CellPos,
}

impl CalcView {
    pub fn new(controller: Arc<CalcController>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("calc-view");

        // Toolbar
        let toolbar = Self::create_toolbar();
        container.append(&toolbar);

        // Formula bar
        let formula_bar_box = GtkBox::new(Orientation::Horizontal, 6);
        formula_bar_box.add_css_class("formula-bar");

        let cell_ref_label = Label::new(Some("A1"));
        cell_ref_label.add_css_class("cell-ref");
        cell_ref_label.set_width_chars(6);
        formula_bar_box.append(&cell_ref_label);

        let formula_bar = Entry::new();
        formula_bar.set_hexpand(true);
        formula_bar.set_placeholder_text(Some("Enter formula or value (e.g., =SUM(A1:A10))"));
        formula_bar_box.append(&formula_bar);
        container.append(&formula_bar_box);

        // Sheet tabs
        let sheet_tabs = GtkBox::new(Orientation::Horizontal, 0);
        sheet_tabs.add_css_class("sheet-tabs");
        container.append(&sheet_tabs);

        // Spreadsheet grid in scrolled window
        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

        let grid = Grid::new();
        grid.set_row_homogeneous(false);
        grid.set_column_homogeneous(false);
        grid.set_row_spacing(0);
        grid.set_column_spacing(0);
        scrolled.set_child(Some(&grid));
        container.append(&scrolled);

        let view = Self {
            container,
            grid,
            controller: Some(controller),
            visible_rows: 50,
            visible_cols: 26,
            start_row: 0,
            start_col: 0,
            formula_bar,
            cell_ref_label,
            sheet_tabs,
            cell_labels: std::collections::HashMap::new(),
            active_cell: CellPos::new(0, 0),
        };

        view.build_grid();
        view.connect_signals();
        view
    }

    fn create_toolbar() -> Toolbar {
        let toolbar = Toolbar::new();
        toolbar.add_css_class("calc-toolbar");

        // File ops
        let new_sheet_btn = ToolButton::new(Some("document-new-symbolic"));
        new_sheet_btn.set_tooltip_text(Some("New Sheet"));
        toolbar.append(&new_sheet_btn);

        toolbar.append(&Separator::new());

        // Edit
        let cut_btn = ToolButton::new(Some("edit-cut-symbolic"));
        cut_btn.set_tooltip_text(Some("Cut (Ctrl+X)"));
        toolbar.append(&cut_btn);

        let copy_btn = ToolButton::new(Some("edit-copy-symbolic"));
        copy_btn.set_tooltip_text(Some("Copy (Ctrl+C)"));
        toolbar.append(&copy_btn);

        let paste_btn = ToolButton::new(Some("edit-paste-symbolic"));
        paste_btn.set_tooltip_text(Some("Paste (Ctrl+V)"));
        toolbar.append(&paste_btn);

        toolbar.append(&Separator::new());

        // Format
        let bold_btn = ToolButton::new(Some("format-text-bold-symbolic"));
        bold_btn.set_tooltip_text(Some("Bold"));
        toolbar.append(&bold_btn);

        let italic_btn = ToolButton::new(Some("format-text-italic-symbolic"));
        italic_btn.set_tooltip_text(Some("Italic"));
        toolbar.append(&italic_btn);

        let align_left = ToolButton::new(Some("format-justify-left-symbolic"));
        toolbar.append(&align_left);

        let align_center = ToolButton::new(Some("format-justify-center-symbolic"));
        toolbar.append(&align_center);

        let align_right = ToolButton::new(Some("format-justify-right-symbolic"));
        toolbar.append(&align_right);

        toolbar.append(&Separator::new());

        // Functions
        let sum_btn = ToolButton::new(Some("autosum-symbolic"));
        sum_btn.set_tooltip_text(Some("AutoSum (Alt+=)"));
        toolbar.append(&sum_btn);

        let func_btn = ToolButton::new(Some("insert-object-symbolic"));
        func_btn.set_tooltip_text(Some("Insert Function"));
        toolbar.append(&func_btn);

        toolbar
    }

    fn build_grid(&mut self) {
        // Clear existing
        self.grid.remove_all();

        // Column headers (A, B, C...)
        for col in 0..self.visible_cols {
            let col_pos = self.start_col + col;
            let header = Label::new(Some(&CellPos::new(col_pos, 0).to_a1()));
            header.add_css_class("col-header");
            header.set_halign(gtk4::Align::Center);
            header.set_valign(gtk4::Align::Center);
            header.set_width_chars(8);
            self.grid.attach(&header, col as i32 + 1, 0, 1, 1);
        }

        // Row headers (1, 2, 3...) and cells
        for row in 0..self.visible_rows {
            let row_pos = self.start_row + row;

            // Row header
            let row_header = Label::new(Some(&(row_pos + 1).to_string()));
            row_header.add_css_class("row-header");
            row_header.set_halign(gtk4::Align::Center);
            row_header.set_valign(gtk4::Align::Center);
            row_header.set_width_chars(4);
            self.grid.attach(&row_header, 0, row as i32 + 1, 1, 1);

            // Cells
            for col in 0..self.visible_cols {
                let col_pos = self.start_col + col;
                let pos = CellPos::new(col_pos, row_pos);

                let cell_label = Label::new(None);
                cell_label.add_css_class("cell");
                cell_label.set_halign(gtk4::Align::Start);
                cell_label.set_valign(gtk4::Align::Center);
                cell_label.set_xalign(0.0);
                cell_label.set_selectable(true);
                cell_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                cell_label.set_width_chars(10);
                cell_label.set_max_width_chars(15);

                // Make clickable
                let event_box = gtk4::EventBox::new();
                event_box.set_child(Some(&cell_label));
                event_box.add_css_class("cell-container");

                // Store reference for updates
                self.cell_labels.insert(pos, cell_label.clone());

                self.grid.attach(&event_box, col as i32 + 1, row as i32 + 1, 1, 1);
            }
        }
    }

    fn connect_signals(&self) {
        let controller = self.controller.clone().unwrap();
        let formula_bar = self.formula_bar.clone();
        let grid = self.grid.clone();

        // Formula bar activation (Enter key)
        formula_bar.connect_activate(move |entry| {
            let text = entry.text().to_string();
            controller.on_formula_entered(text);
        });

        // Keyboard navigation
        let key_controller = EventControllerKey::new();
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        key_controller.connect_key_pressed(move |_, keyval, keycode, state| {
            view_clone.handle_key_press(keyval, state, &controller_clone)
        });
        grid.add_controller(key_controller);

        // Cell click handling (via gesture)
        let click_gesture = gtk4::GestureClick::new();
        click_gesture.set_button(0); // Any button
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        click_gesture.connect_pressed(move |_, n_press, x, y| {
            if n_press == 1 {
                view_clone.handle_cell_click(x as i32, y as i32, &controller_clone);
            }
        });
        grid.add_controller(click_gesture);
    }

    fn handle_key_press(&self, keyval: u32, state: ModifierType, controller: &Arc<CalcController>) -> glib::Propagation {
        let ctrl = state.contains(ModifierType::CONTROL_MASK);
        let shift = state.contains(ModifierType::SHIFT_MASK);

        let (mut row, mut col) = (self.active_cell.row as i32, self.active_cell.col as i32);
        let mut handled = false;

        match (keyval, ctrl, shift) {
            // Navigation
            (Key::Up, false, _) => { row -= 1; handled = true; }
            (Key::Down, false, _) => { row += 1; handled = true; }
            (Key::Left, false, _) => { col -= 1; handled = true; }
            (Key::Right, false, _) => { col += 1; handled = true; }
            (Key::Tab, false, false) => { col += 1; handled = true; }
            (Key::Tab, false, true) => { col -= 1; handled = true; } // Shift+Tab
            (Key::Return, false, _) => { row += 1; handled = true; }
            (Key::Return, true, _) => { /* Ctrl+Enter - stay in cell */ handled = true; }
            (Key::PageUp, false, _) => { row -= 20; handled = true; }
            (Key::PageDown, false, _) => { row += 20; handled = true; }
            (Key::Home, false, _) => { col = 0; handled = true; }
            (Key::End, false, _) => { col = 16383; handled = true; } // Max col
            // Ctrl+Home = A1
            (Key::Home, true, _) => { row = 0; col = 0; handled = true; }
            // Insert function
            (Key::Equal, true, true) => { // Ctrl+Shift+= (Alt+= on some layouts)
                controller.insert_function("SUM");
                handled = true;
            }
            _ => {}
        }

        if handled {
            let new_row = row.clamp(0, 1048575) as u32;
            let new_col = col.clamp(0, 16383) as u32;
            controller.set_active_cell(CellPos::new(new_col, new_row));
            return glib::Propagation::Stop;
        }

        glib::Propagation::Proceed
    }

    fn handle_cell_click(&self, x: i32, y: i32, controller: &Arc<CalcController>) {
        // Convert widget coordinates to cell position
        // This is simplified - real implementation would use grid.child_at()
        // For now, just notify controller of click
        controller.on_cell_clicked(self.active_cell);
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    /// Update visible grid with model data
    pub fn refresh_grid(&self) {
        let controller = self.controller.as_ref().unwrap();
        let sheet = controller.model().active_sheet();

        for row in 0..self.visible_rows {
            for col in 0..self.visible_cols {
                let pos = CellPos::new(self.start_col + col, self.start_row + row);
                if let Some(label) = self.cell_labels.get(&pos) {
                    let cell = sheet.get_cell(pos);
                    // Show computed value for formulas, otherwise stored value
                    let display_value = if cell.value.is_formula() {
                        cell.computed_value.as_ref().unwrap_or(&cell.value)
                    } else {
                        &cell.value
                    };
                    label.set_text(&display_value.as_text());
                }
            }
        }
    }

    /// Update formula bar with active cell's value
    pub fn update_formula_bar(&self, pos: CellPos, value: &CellValue) {
        self.formula_bar.set_text(&value.as_text());
        self.cell_ref_label.set_text(&pos.to_a1());
    }

    /// Set active cell and update formula bar
    pub fn set_active_cell(&self, pos: CellPos) {
        self.active_cell = pos;
        self.cell_ref_label.set_text(&pos.to_a1());

        let controller = self.controller.as_ref().unwrap();
        let sheet = controller.model().active_sheet();
        let cell = sheet.get_cell(pos);
        let display_value = if cell.value.is_formula() {
            cell.computed_value.as_ref().unwrap_or(&cell.value)
        } else {
            &cell.value
        };
        self.formula_bar.set_text(&display_value.as_text());
    }

    /// Update sheet tabs
    pub fn update_sheet_tabs(&self) {
        let controller = self.controller.as_ref().unwrap();
        let model = controller.model();

        // Clear existing
        while let Some(child) = self.sheet_tabs.first_child() {
            self.sheet_tabs.remove(&child);
        }

        // Add sheet buttons
        for (idx, sheet) in model.sheets().iter().enumerate() {
            let btn = Button::new();
            btn.set_label(sheet.name());
            if idx == *model.active_sheet.read() {
                btn.add_css_class("active");
            }
            let controller_clone = controller.clone();
            btn.connect_clicked(move |_| {
                controller_clone.set_active_sheet(idx);
            });
            self.sheet_tabs.append(&btn);
        }

        // Add new sheet button
        let add_btn = Button::from_icon_name("list-add-symbolic");
        add_btn.add_css_class("flat");
        let controller_clone = controller.clone();
        add_btn.connect_clicked(move |_| {
            controller_clone.add_sheet();
        });
        self.sheet_tabs.append(&add_btn);
    }
}

impl Clone for CalcView {
    fn clone(&self) -> Self {
        Self {
            container: self.container.clone(),
            grid: self.grid.clone(),
            controller: self.controller.clone(),
            visible_rows: self.visible_rows,
            visible_cols: self.visible_cols,
            start_row: self.start_row,
            start_col: self.start_col,
            formula_bar: self.formula_bar.clone(),
            cell_ref_label: self.cell_ref_label.clone(),
            sheet_tabs: self.sheet_tabs.clone(),
            cell_labels: self.cell_labels.clone(),
            active_cell: self.active_cell,
        }
    }
}