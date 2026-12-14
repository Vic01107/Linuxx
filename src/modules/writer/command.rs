use crate::core::Command;
use crate::modules::writer::model::{WriterModel, FormatType};
use anyhow::Result;
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextIter, TextTagTable};
use std::sync::Arc;

/// Command for inserting plain text at a position
pub struct InsertTextCommand {
    buffer: TextBuffer,
    position: i32,
    text: String,
    executed: bool,
}

impl InsertTextCommand {
    pub fn new(buffer: TextBuffer, position: i32, text: String) -> Self {
        Self {
            buffer,
            position,
            text,
            executed: false,
        }
    }
}

impl Command for InsertTextCommand {
    fn execute(&mut self) -> Result<()> {
        if !self.executed {
            let iter = self.buffer.iter_at_offset(self.position);
            self.buffer.insert(&iter, &self.text);
            self.executed = true;
        }
        Ok(())
    }

    fn undo(&mut self) -> Result<()> {
        if self.executed {
            let start = self.buffer.iter_at_offset(self.position);
            let mut end = start.clone();
            end.forward_chars(self.text.len() as i32);
            self.buffer.delete(&start, &end);
            self.executed = false;
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Insert text: '{}'", self.text.chars().take(20).collect::<String>())
    }
}

/// Command for deleting a range of text
pub struct DeleteTextCommand {
    buffer: TextBuffer,
    start: i32,
    end: i32,
    deleted_text: String,
    executed: bool,
}

impl DeleteTextCommand {
    pub fn new(buffer: TextBuffer, start: i32, end: i32) -> Self {
        let start_iter = buffer.iter_at_offset(start);
        let end_iter = buffer.iter_at_offset(end);
        let deleted_text = buffer.text(&start_iter, &end_iter, false).to_string();
        Self {
            buffer,
            start,
            end,
            deleted_text,
            executed: false,
        }
    }
}

impl Command for DeleteTextCommand {
    fn execute(&mut self) -> Result<()> {
        if !self.executed {
            let start_iter = self.buffer.iter_at_offset(self.start);
            let end_iter = self.buffer.iter_at_offset(self.end);
            self.buffer.delete(&start_iter, &end_iter);
            self.executed = true;
        }
        Ok(())
    }

    fn undo(&mut self) -> Result<()> {
        if self.executed {
            let iter = self.buffer.iter_at_offset(self.start);
            self.buffer.insert(&iter, &self.deleted_text);
            self.executed = false;
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Delete text: '{}'", self.deleted_text.chars().take(20).collect::<String>())
    }
}

/// Command for applying/removing a format tag
pub struct FormatCommand {
    buffer: TextBuffer,
    format_type: FormatType,
    start: i32,
    end: i32,
    applied: bool,  // true = apply, false = remove
    executed: bool,
}

impl FormatCommand {
    pub fn new(buffer: TextBuffer, format_type: FormatType, start: i32, end: i32, applied: bool) -> Self {
        Self {
            buffer,
            format_type,
            start,
            end,
            applied,
            executed: false,
        }
    }
}

impl Command for FormatCommand {
    fn execute(&mut self) -> Result<()> {
        if !self.executed {
            let start_iter = self.buffer.iter_at_offset(self.start);
            let end_iter = self.buffer.iter_at_offset(self.end);
            let tag_name = self.format_type.tag_name();

            if self.applied {
                self.buffer.apply_tag_by_name(tag_name, &start_iter, &end_iter);
            } else {
                self.buffer.remove_tag_by_name(tag_name, &start_iter, &end_iter);
            }
            self.executed = true;
        }
        Ok(())
    }

    fn undo(&mut self) -> Result<()> {
        if self.executed {
            let start_iter = self.buffer.iter_at_offset(self.start);
            let end_iter = self.buffer.iter_at_offset(self.end);
            let tag_name = self.format_type.tag_name();

            // Reverse the operation
            if self.applied {
                self.buffer.remove_tag_by_name(tag_name, &start_iter, &end_iter);
            } else {
                self.buffer.apply_tag_by_name(tag_name, &start_iter, &end_iter);
            }
            self.executed = false;
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("{:?} {}", if self.applied { "Apply" } else { "Remove" }, self.format_type.tag_name())
    }
}

/// Command for list toggle
pub struct ListCommand {
    buffer: TextBuffer,
    list_type: String, // "bullet" or "numbered"
    start: i32,
    end: i32,
    was_list: bool,
    executed: bool,
}

impl ListCommand {
    pub fn new(buffer: TextBuffer, list_type: String, start: i32, end: i32, was_list: bool) -> Self {
        Self {
            buffer,
            list_type,
            start,
            end,
            was_list,
            executed: false,
        }
    }
}

impl Command for ListCommand {
    fn execute(&mut self) -> Result<()> {
        if !self.executed {
            let start_iter = self.buffer.iter_at_offset(self.start);
            let end_iter = self.buffer.iter_at_offset(self.end);
            let tag_name = if self.list_type == "bullet" { "list-bullet" } else { "list-numbered" };

            if self.was_list {
                // Remove list formatting
                self.buffer.remove_tag_by_name(tag_name, &start_iter, &end_iter);
                self.buffer.remove_tag_by_name("list-indent", &start_iter, &end_iter);
            } else {
                // Apply to paragraphs
                let mut iter = start_iter.clone();
                while iter <= end_iter {
                    let para_start = iter.clone();
                    para_start.set_line_offset(0);
                    let para_end = iter.clone();
                    if !para_end.ends_line() {
                        para_end.forward_to_line_end();
                    }
                    self.buffer.apply_tag_by_name(tag_name, &para_start, &para_end);
                    if !iter.forward_line() { break; }
                }
            }
            self.executed = true;
        }
        Ok(())
    }

    fn undo(&mut self) -> Result<()> {
        if self.executed {
            let start_iter = self.buffer.iter_at_offset(self.start);
            let end_iter = self.buffer.iter_at_offset(self.end);
            let tag_name = if self.list_type == "bullet" { "list-bullet" } else { "list-numbered" };

            if self.was_list {
                // Re-apply list
                let mut iter = start_iter.clone();
                while iter <= end_iter {
                    let para_start = iter.clone();
                    para_start.set_line_offset(0);
                    let para_end = iter.clone();
                    if !para_end.ends_line() {
                        para_end.forward_to_line_end();
                    }
                    self.buffer.apply_tag_by_name(tag_name, &para_start, &para_end);
                    if !iter.forward_line() { break; }
                }
            } else {
                // Remove list
                self.buffer.remove_tag_by_name(tag_name, &start_iter, &end_iter);
                self.buffer.remove_tag_by_name("list-indent", &start_iter, &end_iter);
            }
            self.executed = false;
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("{} list", if self.was_list { "Remove" } else { "Apply" })
    }
}

/// Composite command for typing (groups rapid insertions)
pub struct TypingCommand {
    buffer: TextBuffer,
    insertions: Vec<(i32, String)>, // (position, text)
    executed: bool,
}

impl TypingCommand {
    pub fn new(buffer: TextBuffer) -> Self {
        Self {
            buffer,
            insertions: Vec::new(),
            executed: false,
        }
    }

    pub fn add_insertion(&mut self, position: i32, text: String) {
        self.insertions.push((position, text));
    }
}

impl Command for TypingCommand {
    fn execute(&mut self) -> Result<()> {
        if !self.executed {
            // Execute in reverse order to maintain positions
            for (pos, text) in self.insertions.iter().rev() {
                let iter = self.buffer.iter_at_offset(*pos);
                self.buffer.insert(&iter, text);
            }
            self.executed = true;
        }
        Ok(())
    }

    fn undo(&mut self) -> Result<()> {
        if self.executed {
            for (pos, text) in &self.insertions {
                let start = self.buffer.iter_at_offset(*pos);
                let mut end = start.clone();
                end.forward_chars(text.len() as i32);
                self.buffer.delete(&start, &end);
            }
            self.executed = false;
        }
        Ok(())
    }

    fn description(&self) -> String {
        "Typing".to_string()
    }
}