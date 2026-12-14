use crate::modules::writer::model::{WriterModel, FormatType};
use crate::modules::writer::view::WriterView;
use crate::modules::writer::command::{InsertTextCommand, DeleteTextCommand, FormatCommand, ListCommand, TypingCommand};
use crate::modules::writer::pdf_export::export_writer_to_pdf;
use gdk4::ModifierType;
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextIter};
use std::path::PathBuf;
use std::sync::Arc;

/// Writer controller - handles user interactions, coordinates model and view
pub struct WriterController {
    model: Arc<WriterModel>,
    view: Option<Arc<WriterView>>,
    // For grouping rapid typing into single undo unit
    typing_command: std::sync::Mutex<Option<TypingCommand>>,
    last_typing_time: std::sync::Mutex<std::time::Instant>,
}

impl WriterController {
    pub fn new(model: Arc<WriterModel>) -> Self {
        Self {
            model,
            view: None,
            typing_command: std::sync::Mutex::new(None),
            last_typing_time: std::sync::Mutex::new(std::time::Instant::now()),
        }
    }

    pub fn set_view(&mut self, view: Arc<WriterView>) {
        self.view = Some(view);
    }

    pub fn model(&self) -> &Arc<WriterModel> {
        &self.model
    }

    pub fn view(&self) -> Option<&Arc<WriterView>> {
        self.view.as_ref()
    }

    /// Called when text changes in the buffer (from view)
    pub fn on_text_changed(&self, buffer: &TextBuffer) {
        // This is called for every change - we don't record commands here
        // because the actual insertion/deletion is handled by GTK's TextBuffer
        // Commands are recorded by the specific action methods (apply_format, etc.)
        *self.model.modified.write() = true;

        if let Some(view) = &self.view {
            view.update_toolbar_state();
        }
    }

    /// Toggle a format (bold, italic, underline, etc.)
    pub fn toggle_format(&self, format: FormatType) {
        self.model.apply_format(format, true); // Model determines current state
        self.refresh_view();
    }

    /// Apply font family
    pub fn apply_font_family(&self, family: &str) {
        self.model.apply_font_family(family);
        self.refresh_view();
    }

    /// Apply font size
    pub fn apply_font_size(&self, size_pt: f64) {
        self.model.apply_font_size(size_pt);
        self.refresh_view();
    }

    /// Apply foreground color
    pub fn apply_foreground_color(&self, color: &str) {
        self.model.apply_foreground_color(color);
        self.refresh_view();
    }

    /// Apply background color
    pub fn apply_background_color(&self, color: &str) {
        self.model.apply_background_color(color);
        self.refresh_view();
    }

    /// Apply paragraph alignment
    pub fn apply_alignment(&self, alignment: gtk4::Justification) {
        self.model.apply_alignment(alignment);
        self.refresh_view();
    }

    /// Toggle bullet list
    pub fn toggle_bullet_list(&self) {
        self.model.toggle_bullet_list();
        self.refresh_view();
    }

    /// Toggle numbered list
    pub fn toggle_numbered_list(&self) {
        self.model.toggle_numbered_list();
        self.refresh_view();
    }

    /// Insert text at cursor (for paste, etc.)
    pub fn insert_text(&self, text: &str) {
        let buffer = self.model.buffer();
        let cursor = buffer.insert_mark().get_iter();
        let pos = cursor.offset();

        let command = InsertTextCommand::new(buffer.clone(), pos, text.to_string());
        self.model.push_command(Box::new(command));

        // Execute immediately
        command.execute().ok();
        self.refresh_view();
    }

    /// Handle key press for typing (groups into TypingCommand)
    pub fn handle_typing(&self, text: &str) {
        let buffer = self.model.buffer();
        let cursor = buffer.insert_mark().get_iter();
        let pos = cursor.offset();

        let now = std::time::Instant::now();
        let mut last_time = self.last_typing_time.lock().unwrap();
        let mut typing_cmd = self.typing_command.lock().unwrap();

        // If more than 500ms since last keystroke, start new typing command
        if now.duration_since(*last_time).as_millis() > 500 {
            if let Some(cmd) = typing_cmd.take() {
                self.model.push_command(Box::new(cmd));
            }
            *typing_cmd = Some(TypingCommand::new(buffer.clone()));
        }

        if let Some(cmd) = typing_cmd.as_mut() {
            cmd.add_insertion(pos, text.to_string());
        }

        *last_time = now;
    }

    /// Finalize current typing command (call on non-typing action)
    pub fn finalize_typing(&self) {
        let mut typing_cmd = self.typing_command.lock().unwrap();
        if let Some(cmd) = typing_cmd.take() {
            self.model.push_command(Box::new(cmd));
        }
    }

    /// Undo last action
    pub fn undo(&self) {
        self.finalize_typing();
        if self.model.undo() {
            self.refresh_view();
        }
    }

    /// Redo last undone action
    pub fn redo(&self) {
        self.finalize_typing();
        if self.model.redo() {
            self.refresh_view();
        }
    }

    /// Handle key press events
    pub fn handle_key_press(&self, keyval: u32, state: ModifierType) -> bool {
        let ctrl = state.contains(ModifierType::CONTROL_MASK);
        let shift = state.contains(ModifierType::SHIFT_MASK);

        match (keyval, ctrl, shift) {
            // Undo/Redo
            (gdk4::Key::z, true, false) => {
                self.undo();
                true
            }
            (gdk4::Key::z, true, true) | (gdk4::Key::y, true, false) => {
                self.redo();
                true
            }
            // Formatting
            (gdk4::Key::b, true, _) => {
                self.toggle_format(FormatType::Bold);
                true
            }
            (gdk4::Key::i, true, _) => {
                self.toggle_format(FormatType::Italic);
                true
            }
            (gdk4::Key::u, true, _) => {
                self.toggle_format(FormatType::Underline);
                true
            }
            (gdk4::Key::x, true, true) => {
                self.toggle_format(FormatType::Strikethrough);
                true
            }
            // Alignment
            (gdk4::Key::l, true, _) => {
                self.apply_alignment(gtk4::Justification::Left);
                true
            }
            (gdk4::Key::e, true, _) => {
                self.apply_alignment(gtk4::Justification::Center);
                true
            }
            (gdk4::Key::r, true, _) => {
                self.apply_alignment(gtk4::Justification::Right);
                true
            }
            (gdk4::Key::j, true, _) => {
                self.apply_alignment(gtk4::Justification::Fill);
                true
            }
            // Lists
            (gdk4::Key::Key_8, true, true) => { // Ctrl+Shift+8
                self.toggle_bullet_list();
                true
            }
            (gdk4::Key::Key_7, true, true) => { // Ctrl+Shift+7
                self.toggle_numbered_list();
                true
            }
            _ => false,
        }
    }

    /// Handle key release (for typing detection)
    pub fn handle_key_release(&self, keyval: u32, _state: ModifierType) {
        // Printable characters trigger typing handling
        if keyval >= gdk4::Key::space as u32 && keyval <= gdk4::Key::asciitilde as u32 {
            let ch = char::from_u32(keyval).unwrap_or(' ');
            self.handle_typing(&ch.to_string());
        }
    }

    /// Refresh view toolbar state
    fn refresh_view(&self) {
        if let Some(view) = &self.view {
            view.update_toolbar_state();
        }
    }

    // ==================== File Operations ====================

    /// Save document
    pub fn save(&mut self) -> Result<(), anyhow::Error> {
        self.finalize_typing();
        let path = self.model.path.read().clone();
        if let Some(path) = path {
            if path.extension().and_then(|s| s.to_str()) == Some("odt") {
                self.model.save_odt(&path)?;
            } else {
                std::fs::write(&path, self.model.plain_text().as_bytes())?;
            }
            *self.model.modified.write() = false;
            Ok(())
        } else {
            Err(anyhow::anyhow!("No path set"))
        }
    }

    /// Save document as
    pub fn save_as(&mut self, path: std::path::PathBuf) -> Result<(), anyhow::Error> {
        self.finalize_typing();
        if path.extension().and_then(|s| s.to_str()) == Some("odt") {
            self.model.save_odt(&path)?;
        } else {
            std::fs::write(&path, self.model.plain_text().as_bytes())?;
        }
        self.model.set_path(path);
        *self.model.modified.write() = false;
        Ok(())
    }

    /// Load ODT file
    pub fn load_odt(&mut self, path: &std::path::PathBuf) -> Result<(), anyhow::Error> {
        self.finalize_typing();
        self.model.load_odt(path)?;
        *self.model.modified.write() = false;
        self.refresh_view();
        Ok(())
    }

    /// Export to PDF
    pub fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        export_writer_to_pdf(self.model.clone(), &path)
    }
}