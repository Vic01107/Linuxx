use crate::core::{Document, DocumentType};
use crate::modules::writer::command::{WriterCommand, FormatCommand, InsertTextCommand, DeleteTextCommand, ListCommand};
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextTag, TextTagTable, TextIter};
use parking_lot::RwLock;
use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

/// Writer document model - rich text with TextBuffer, tags, styles, lists
#[derive(Debug)]
pub struct WriterModel {
    /// GTK TextBuffer - holds rich text content
    buffer: TextBuffer,
    /// Document title
    title: RwLock<String>,
    /// File path if saved
    path: RwLock<Option<PathBuf>>,
    /// Modified flag
    modified: RwLock<bool>,
    /// Style definitions (name -> tag properties)
    styles: RwLock<HashMap<String, StyleDefinition>>,
    /// List styles
    list_styles: RwLock<HashMap<String, ListStyleDefinition>>,
    /// Undo stack (commands)
    undo_stack: RwLock<Vec<Box<dyn WriterCommand>>>,
    /// Redo stack
    redo_stack: RwLock<Vec<Box<dyn WriterCommand>>>,
    /// Whether we're in an undo/redo operation (to avoid double-recording)
    in_undo_redo: RwLock<bool>,
}

/// Text style definition
#[derive(Debug, Clone)]
pub struct StyleDefinition {
    pub name: String,
    pub font_family: Option<String>,
    pub font_size: Option<i32>,        // Pango units (1024 = 1pt)
    pub weight: Option<i32>,           // PANGO_WEIGHT_*
    pub style: Option<pango::Style>,   // Normal, Italic, Oblique
    pub underline: Option<pango::Underline>,
    pub strikethrough: Option<bool>,
    pub foreground: Option<String>,    // CSS color
    pub background: Option<String>,
    pub paragraph_alignment: Option<gtk4::Justification>,
    pub line_spacing: Option<f64>,
    pub margin_top: Option<i32>,
    pub margin_bottom: Option<i32>,
    pub margin_left: Option<i32>,
    pub margin_right: Option<i32>,
    pub first_line_indent: Option<i32>,
    pub list_style: Option<String>,    // Reference to list style
}

impl Default for StyleDefinition {
    fn default() -> Self {
        Self {
            name: String::new(),
            font_family: Some("Noto Serif".to_string()),
            font_size: Some(12 * 1024), // 12pt
            weight: Some(pango::Weight::Normal.into()),
            style: Some(pango::Style::Normal),
            underline: Some(pango::Underline::None),
            strikethrough: Some(false),
            foreground: None,
            background: None,
            paragraph_alignment: Some(gtk4::Justification::Left),
            line_spacing: Some(1.5),
            margin_top: Some(0),
            margin_bottom: Some(6 * 1024), // 6pt
            margin_left: Some(0),
            margin_right: Some(0),
            first_line_indent: Some(0),
            list_style: None,
        }
    }
}

/// List style definition
#[derive(Debug, Clone)]
pub struct ListStyleDefinition {
    pub name: String,
    pub levels: Vec<ListLevelStyle>,
}

#[derive(Debug, Clone)]
pub struct ListLevelStyle {
    pub level: u32,
    pub number_format: String,       // "1.", "a)", "•", etc.
    pub start_value: i32,
    pub font_family: Option<String>,
    pub font_size: Option<i32>,
    pub weight: Option<i32>,
    pub color: Option<String>,
    pub indent: i32,
    pub text_indent: i32,
}

impl WriterModel {
    pub fn new() -> Self {
        // Create TextTagTable with default tags
        let tag_table = TextTagTable::new();
        let buffer = TextBuffer::new(Some(&tag_table));

        let model = Self {
            buffer,
            title: RwLock::new("Untitled".to_string()),
            path: RwLock::new(None),
            modified: RwLock::new(false),
            styles: RwLock::new(HashMap::new()),
            list_styles: RwLock::new(HashMap::new()),
            undo_stack: RwLock::new(Vec::new()),
            redo_stack: RwLock::new(Vec::new()),
            in_undo_redo: RwLock::new(false),
        };

        model.init_default_tags();
        model.init_default_styles();
        model
    }

    /// Initialize default text tags in the buffer's tag table
    fn init_default_tags(&self) {
        let tag_table = self.buffer.tag_table();

        // Character formatting tags
        Self::create_tag(&tag_table, "bold", &[("weight", pango::Weight::Bold.to_value())]);
        Self::create_tag(&tag_table, "italic", &[("style", pango::Style::Italic.to_value())]);
        Self::create_tag(&tag_table, "underline", &[("underline", pango::Underline::Single.to_value())]);
        Self::create_tag(&tag_table, "strikethrough", &[("strikethrough", true.to_value())]);
        Self::create_tag(&tag_table, "superscript", &[("rise", (5 * 1024).to_value())]); // 5pt
        Self::create_tag(&tag_table, "subscript", &[("rise", (-5 * 1024).to_value())]);

        // Font family/size tags (created dynamically)
        // Color tags (created dynamically)

        // Paragraph tags
        Self::create_tag(&tag_table, "align-left", &[("justification", gtk4::Justification::Left.to_value())]);
        Self::create_tag(&tag_table, "align-center", &[("justification", gtk4::Justification::Center.to_value())]);
        Self::create_tag(&tag_table, "align-right", &[("justification", gtk4::Justification::Right.to_value())]);
        Self::create_tag(&tag_table, "align-justify", &[("justification", gtk4::Justification::Fill.to_value())]);

        // List tags
        Self::create_tag(&tag_table, "list-bullet", &[
            ("paragraph-background", "transparent".to_value()),
            ("left-margin", (36 * 1024).to_value()), // 36pt
            ("indent", (-18 * 1024).to_value()),     // -18pt
        ]);
        Self::create_tag(&tag_table, "list-numbered", &[
            ("left-margin", (36 * 1024).to_value()),
            ("indent", (-18 * 1024).to_value()),
        ]);
    }

    fn create_tag(tag_table: &TextTagTable, name: &str, properties: &[(&str, glib::Value)]) {
        let tag = TextTag::new(Some(name));
        for (prop, value) in properties {
            tag.set_property(*prop, value);
        }
        tag_table.add(&tag).ok();
    }

    fn init_default_styles(&self) {
        let mut styles = self.styles.write();

        // Default paragraph style
        styles.insert("Default".to_string(), StyleDefinition::default());

        // Heading styles
        for (level, size) in [(1, 24), (2, 20), (3, 16), (4, 14), (5, 12), (6, 11)] {
            let mut style = StyleDefinition::default();
            style.name = format!("Heading {}", level);
            style.font_size = Some(size * 1024);
            style.weight = Some((pango::Weight::Bold as i32));
            style.margin_top = Some((18 - level * 2) * 1024);
            style.margin_bottom = Some((12 - level) * 1024);
            styles.insert(format!("Heading {}", level), style);
        }

        // List styles
        let mut list_styles = self.list_styles.write();
        list_styles.insert("Bullet".to_string(), ListStyleDefinition {
            name: "Bullet".to_string(),
            levels: vec![ListLevelStyle {
                level: 0,
                number_format: "•".to_string(),
                start_value: 1,
                font_family: None,
                font_size: None,
                weight: None,
                color: None,
                indent: 36 * 1024,
                text_indent: -18 * 1024,
            }],
        });
        list_styles.insert("Numbered".to_string(), ListStyleDefinition {
            name: "Numbered".to_string(),
            levels: vec![ListLevelStyle {
                level: 0,
                number_format: "1.".to_string(),
                start_value: 1,
                font_family: None,
                font_size: None,
                weight: None,
                color: None,
                indent: 36 * 1024,
                text_indent: -18 * 1024,
            }],
        });
    }

    /// Get the TextBuffer for the view
    pub fn buffer(&self) -> &TextBuffer {
        &self.buffer
    }

    /// Get plain text content
    pub fn plain_text(&self) -> String {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.text(&start, &end, false).to_string()
    }

    /// Get rich text content (serialized with tags)
    pub fn rich_text(&self) -> Vec<u8> {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.serialize(&self.buffer, &start, &end)
    }

    /// Set content from plain text
    pub fn set_plain_text(&self, text: &str) {
        self.buffer.set_text(text);
        *self.modified.write() = true;
    }

    /// Set content from rich text bytes
    pub fn set_rich_text(&self, data: &[u8]) -> Result<(), anyhow::Error> {
        let start = self.buffer.start_iter();
        self.buffer.deserialize(&self.buffer, &start, data)?;
        *self.modified.write() = true;
        Ok(())
    }

    /// Apply character format to selection or insertion point
    pub fn apply_format(&self, format: FormatType, value: bool) {
        let (start, end) = self.get_selection_bounds();
        let tag_name = format.tag_name();

        if value {
            self.buffer.apply_tag_by_name(tag_name, &start, &end);
        } else {
            self.buffer.remove_tag_by_name(tag_name, &start, &end);
        }
        self.record_format_command(format, start, end, value);
    }

    /// Apply font family
    pub fn apply_font_family(&self, family: &str) {
        let (start, end) = self.get_selection_bounds();
        let tag_name = format!("font-{}", family.replace(' ', "-"));
        self.ensure_font_tag(&tag_name, family);
        self.buffer.apply_tag_by_name(&tag_name, &start, &end);
        self.record_format_command(FormatType::FontFamily(family.to_string()), start, end, true);
    }

    /// Apply font size (in points)
    pub fn apply_font_size(&self, size_pt: f64) {
        let (start, end) = self.get_selection_bounds();
        let size_pango = (size_pt * 1024.0) as i32;
        let tag_name = format!("size-{}", size_pt);
        self.ensure_size_tag(&tag_name, size_pango);
        self.buffer.apply_tag_by_name(&tag_name, &start, &end);
        self.record_format_command(FormatType::FontSize(size_pt), start, end, true);
    }

    /// Apply foreground color
    pub fn apply_foreground_color(&self, color: &str) {
        let (start, end) = self.get_selection_bounds();
        let tag_name = format!("fg-{}", color.replace('#', ""));
        self.ensure_color_tag(&tag_name, color, true);
        self.buffer.apply_tag_by_name(&tag_name, &start, &end);
        self.record_format_command(FormatType::ForegroundColor(color.to_string()), start, end, true);
    }

    /// Apply background color
    pub fn apply_background_color(&self, color: &str) {
        let (start, end) = self.get_selection_bounds();
        let tag_name = format!("bg-{}", color.replace('#', ""));
        self.ensure_color_tag(&tag_name, color, false);
        self.buffer.apply_tag_by_name(&tag_name, &start, &end);
        self.record_format_command(FormatType::BackgroundColor(color.to_string()), start, end, true);
    }

    /// Apply paragraph alignment
    pub fn apply_alignment(&self, alignment: gtk4::Justification) {
        let (start, end) = self.get_selection_bounds();
        let tag_name = match alignment {
            gtk4::Justification::Left => "align-left",
            gtk4::Justification::Center => "align-center",
            gtk4::Justification::Right => "align-right",
            gtk4::Justification::Fill => "align-justify",
        };
        // Apply to whole paragraphs
        let mut iter = start;
        while iter < end {
            let para_start = iter.clone();
            para_start.set_line_offset(0);
            let para_end = iter.clone();
            if !para_end.ends_line() {
                para_end.forward_to_line_end();
            }
            self.buffer.apply_tag_by_name(tag_name, &para_start, &para_end);
            if !iter.forward_line() { break; }
        }
        self.record_format_command(FormatType::Alignment(alignment), start, end, true);
    }

    /// Toggle bullet list
    pub fn toggle_bullet_list(&self) {
        let (start, end) = self.get_selection_bounds();
        self.toggle_list("list-bullet", "Bullet", &start, &end);
    }

    /// Toggle numbered list
    pub fn toggle_numbered_list(&self) {
        let (start, end) = self.get_selection_bounds();
        self.toggle_list("list-numbered", "Numbered", &start, &end);
    }

    fn toggle_list(&self, tag_name: &str, list_style: &str, start: &TextIter, end: &TextIter) {
        // Check if already in list
        let has_tag = self.buffer.iter_has_tag(start, tag_name);

        if has_tag {
            // Remove list formatting
            self.buffer.remove_tag_by_name(tag_name, start, end);
            // Also remove indent tags
            self.buffer.remove_tag_by_name("list-indent", start, end);
        } else {
            // Apply list formatting to paragraphs
            let mut iter = start.clone();
            while iter <= *end {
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
        self.record_format_command(FormatType::List(list_style.to_string()), *start, *end, !has_tag);
    }

    /// Get selection bounds (or cursor position if no selection)
    fn get_selection_bounds(&self) -> (TextIter, TextIter) {
        if self.buffer.has_selection() {
            let (start, end) = self.buffer.selection_bounds();
            (start, end)
        } else {
            let cursor = self.buffer.insert_mark().get_iter();
            (cursor.clone(), cursor)
        }
    }

    /// Check if iterator has a specific tag
    fn iter_has_tag(&self, iter: &TextIter, tag_name: &str) -> bool {
        self.buffer.tag_table().lookup(tag_name)
            .map(|tag| iter.has_tag(&tag))
            .unwrap_or(false)
    }

    /// Ensure font tag exists
    fn ensure_font_tag(&self, tag_name: &str, family: &str) {
        let tag_table = self.buffer.tag_table();
        if tag_table.lookup(tag_name).is_none() {
            let tag = TextTag::new(Some(tag_name));
            tag.set_property("family", family);
            tag_table.add(&tag).ok();
        }
    }

    /// Ensure size tag exists
    fn ensure_size_tag(&self, tag_name: &str, size: i32) {
        let tag_table = self.buffer.tag_table();
        if tag_table.lookup(tag_name).is_none() {
            let tag = TextTag::new(Some(tag_name));
            tag.set_property("size", size);
            tag.set_property("scale", 1.0);
            tag_table.add(&tag).ok();
        }
    }

    /// Ensure color tag exists
    fn ensure_color_tag(&self, tag_name: &str, color: &str, foreground: bool) {
        let tag_table = self.buffer.tag_table();
        if tag_table.lookup(tag_name).is_none() {
            let tag = TextTag::new(Some(tag_name));
            if foreground {
                tag.set_property("foreground", color);
            } else {
                tag.set_property("background", color);
            }
            tag_table.add(&tag).ok();
        }
    }

    /// Record a format command for undo/redo
    fn record_format_command(&self, format: FormatType, start: TextIter, end: TextIter, applied: bool) {
        if *self.in_undo_redo.read() { return; }

        let command = FormatCommand::new(
            self.buffer.clone(),
            format,
            start.offset(),
            end.offset(),
            applied,
        );
        self.push_command(Box::new(command));
    }

    /// Push command to undo stack
    pub fn push_command(&self, command: Box<dyn WriterCommand>) {
        self.undo_stack.write().push(command);
        self.redo_stack.write().clear();
        *self.modified.write() = true;
    }

    /// Undo last command
    pub fn undo(&self) -> bool {
        let mut in_undo = self.in_undo_redo.write();
        *in_undo = true;
        let result = self.perform_undo();
        *in_undo = false;
        result
    }

    fn perform_undo(&self) -> bool {
        let mut undo_stack = self.undo_stack.write();
        if let Some(mut command) = undo_stack.pop() {
            if command.undo().is_ok() {
                self.redo_stack.write().push(command);
                return true;
            }
        }
        false
    }

    /// Redo last undone command
    pub fn redo(&self) -> bool {
        let mut in_undo = self.in_undo_redo.write();
        *in_undo = true;
        let result = self.perform_redo();
        *in_undo = false;
        result
    }

    fn perform_redo(&self) -> bool {
        let mut redo_stack = self.redo_stack.write();
        if let Some(mut command) = redo_stack.pop() {
            if command.execute().is_ok() {
                self.undo_stack.write().push(command);
                return true;
            }
        }
        false
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.read().is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.read().is_empty()
    }

    /// Get cursor position (offset in buffer)
    pub fn cursor_offset(&self) -> i32 {
        self.buffer.insert_mark().get_iter().offset()
    }

    /// Set cursor position
    pub fn set_cursor_offset(&self, offset: i32) {
        let iter = self.buffer.iter_at_offset(offset);
        self.buffer.place_cursor(&iter);
    }

    // ==================== ODT Import/Export ====================

    /// Load from ODT file
    pub fn from_odt(path: &PathBuf) -> Result<Self, anyhow::Error> {
        let model = Self::new();
        model.load_odt(path)?;
        *model.title.write() = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();
        *model.path.write() = Some(path.clone());
        *model.modified.write() = false;
        Ok(model)
    }

    fn load_odt(&self, path: &PathBuf) -> Result<(), anyhow::Error> {
        use zip::ZipArchive;
        use std::io::Read;

        let file = std::fs::File::open(path)?;
        let mut archive = ZipArchive::new(file)?;

        // Read content.xml
        let mut content_xml = String::new();
        archive.by_name("content.xml")?.read_to_string(&mut content_xml)?;

        // Parse ODT content
        self.parse_odt_content(&content_xml)?;

        // Read styles.xml
        if let Ok(mut styles_file) = archive.by_name("styles.xml") {
            let mut styles_xml = String::new();
            styles_file.read_to_string(&mut styles_xml)?;
            self.parse_odt_styles(&styles_xml)?;
        }

        // Read meta.xml
        if let Ok(mut meta_file) = archive.by_name("meta.xml") {
            let mut meta_xml = String::new();
            meta_file.read_to_string(&mut meta_xml)?;
            self.parse_odt_meta(&meta_xml)?;
        }

        Ok(())
    }

    fn parse_odt_content(&self, xml: &str) -> Result<(), anyhow::Error> {
        use quick_xml::events::Event;
        use quick_xml::Reader;

        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);
        let mut buf = Vec::new();

        let mut in_text_p = false;
        let mut current_text = String::new();
        let mut current_style: Option<String> = None;
        let mut list_level: Option<u32> = None;

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    let name = std::str::from_utf8(e.name().as_ref())?;
                    match name {
                        "text:p" => {
                            in_text_p = true;
                            current_text.clear();
                            // Get style name
                            for attr in e.attributes() {
                                let attr = attr?;
                                if attr.key.as_ref() == b"text:style-name" {
                                    current_style = Some(std::str::from_utf8(&attr.value)?.to_string());
                                }
                            }
                        }
                        "text:h" => {
                            in_text_p = true;
                            current_text.clear();
                            for attr in e.attributes() {
                                let attr = attr?;
                                if attr.key.as_ref() == b"text:style-name" {
                                    current_style = Some(std::str::from_utf8(&attr.value)?.to_string());
                                }
                                if attr.key.as_ref() == b"text:outline-level" {
                                    // Heading level
                                }
                            }
                        }
                        "text:span" => {
                            // Inline formatting
                            for attr in e.attributes() {
                                let attr = attr?;
                                if attr.key.as_ref() == b"text:style-name" {
                                    // Apply character style
                                }
                            }
                        }
                        "text:list" => { /* list start */ }
                        "text:list-item" => { /* list item */ }
                        _ => {}
                    }
                }
                Ok(Event::Text(e)) => {
                    if in_text_p {
                        current_text.push_str(&e.unescape()?);
                    }
                }
                Ok(Event::End(ref e)) => {
                    let name = std::str::from_utf8(e.name().as_ref())?;
                    if name == "text:p" || name == "text:h" {
                        in_text_p = false;
                        // Insert paragraph into buffer
                        self.insert_paragraph(&current_text, current_style.as_deref(), list_level)?;
                        current_style = None;
                        list_level = None;
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(anyhow::anyhow!("XML parse error: {}", e)),
                _ => {}
            }
            buf.clear();
        }
        Ok(())
    }

    fn insert_paragraph(&self, text: &str, style_name: Option<&str>, list_level: Option<u32>) -> Result<(), anyhow::Error> {
        let end = self.buffer.end_iter();
        let mut iter = end;

        // Apply paragraph style if exists
        if let Some(style) = style_name {
            if let Some(tag) = self.buffer.tag_table().lookup(style) {
                self.buffer.insert_with_tags(&mut iter, text, &[&tag]);
            } else {
                self.buffer.insert(&mut iter, text);
            }
        } else {
            self.buffer.insert(&mut iter, text);
        }

        // Add newline
        self.buffer.insert(&mut iter, "\n");

        // Apply list formatting if needed
        if let Some(level) = list_level {
            let list_tag = if level == 0 { "list-bullet" } else { "list-numbered" };
            if let Some(tag) = self.buffer.tag_table().lookup(list_tag) {
                let para_start = self.buffer.iter_at_offset(iter.offset() - text.len() as i32 - 1);
                self.buffer.apply_tag(&tag, &para_start, &iter);
            }
        }

        Ok(())
    }

    fn parse_odt_styles(&self, xml: &str) -> Result<(), anyhow::Error> {
        // TODO: Parse styles.xml and create TextTags
        Ok(())
    }

    fn parse_odt_meta(&self, xml: &str) -> Result<(), anyhow::Error> {
        // TODO: Parse meta.xml for title, author, etc.
        Ok(())
    }

    /// Save as ODT file
    pub fn save_odt(&self, path: &PathBuf) -> Result<(), anyhow::Error> {
        use zip::write::FileOptions;
        use zip::CompressionMethod;
        use std::io::Write;

        let file = std::fs::File::create(path)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = FileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(0o644);

        // mimetype (must be first, uncompressed)
        zip.start_file("mimetype", FileOptions::default().compression_method(CompressionMethod::Stored))?;
        zip.write_all(b"application/vnd.oasis.opendocument.text")?;

        // content.xml
        let content_xml = self.generate_odt_content()?;
        zip.start_file("content.xml", options)?;
        zip.write_all(content_xml.as_bytes())?;

        // styles.xml
        let styles_xml = self.generate_odt_styles()?;
        zip.start_file("styles.xml", options)?;
        zip.write_all(styles_xml.as_bytes())?;

        // meta.xml
        let meta_xml = self.generate_odt_meta()?;
        zip.start_file("meta.xml", options)?;
        zip.write_all(meta_xml.as_bytes())?;

        // manifest.xml
        let manifest_xml = self.generate_odt_manifest()?;
        zip.start_file("META-INF/manifest.xml", options)?;
        zip.write_all(manifest_xml.as_bytes())?;

        // settings.xml (minimal)
        let settings_xml = self.generate_odt_settings()?;
        zip.start_file("settings.xml", options)?;
        zip.write_all(settings_xml.as_bytes())?;

        zip.finish()?;
        Ok(())
    }

    fn generate_odt_content(&self) -> Result<String, anyhow::Error> {
        use quick_xml::Writer;
        use quick_xml::events::{Event, BytesStart, BytesEnd, BytesText};
        use std::io::Cursor;

        let mut writer = Writer::new(Cursor::new(Vec::new()));
        writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;

        // office:document-content
        let mut doc = BytesStart::new("office:document-content");
        doc.push_attribute(("xmlns:office", "urn:oasis:names:tc:opendocument:xmlns:office:1.0"));
        doc.push_attribute(("xmlns:text", "urn:oasis:names:tc:opendocument:xmlns:text:1.0"));
        doc.push_attribute(("xmlns:style", "urn:oasis:names:tc:opendocument:xmlns:style:1.0"));
        doc.push_attribute(("office:version", "1.2"));
        writer.write_event(Event::Start(doc))?;

        // office:scripts (empty)
        writer.write_event(Event::Start(BytesStart::new("office:scripts")))?;
        writer.write_event(Event::End(BytesEnd::new("office:scripts")))?;

        // office:font-face-decls (empty)
        writer.write_event(Event::Start(BytesStart::new("office:font-face-decls")))?;
        writer.write_event(Event::End(BytesEnd::new("office:font-face-decls")))?;

        // office:automatic-styles (generated from buffer tags)
        self.write_automatic_styles(&mut writer)?;

        // office:body
        writer.write_event(Event::Start(BytesStart::new("office:body")))?;
        writer.write_event(Event::Start(BytesStart::new("office:text")))?;

        // Iterate buffer paragraphs
        self.write_paragraphs(&mut writer)?;

        writer.write_event(Event::End(BytesEnd::new("office:text")))?;
        writer.write_event(Event::End(BytesEnd::new("office:body")))?;

        writer.write_event(Event::End(BytesEnd::new("office:document-content")))?;

        let data = writer.into_inner().into_inner();
        Ok(String::from_utf8(data)?)
    }

    fn write_automatic_styles(&self, writer: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), anyhow::Error> {
        writer.write_event(Event::Start(BytesStart::new("office:automatic-styles")))?;

        // Generate styles from buffer's tag table
        let tag_table = self.buffer.tag_table();
        let mut style_count = 0;

        tag_table.foreach(|tag| {
            let name = format!("P{}", style_count);
            style_count += 1;

            let mut style = BytesStart::new("style:style");
            style.push_attribute(("style:name", &name));
            style.push_attribute(("style:family", "paragraph"));

            writer.write_event(Event::Start(style))?;

            let mut props = BytesStart::new("style:paragraph-properties");

            // Extract properties from tag
            if let Some(just) = tag.property_value("justification") {
                if let Ok(j) = just.get::<gtk4::Justification>() {
                    let align = match j {
                        gtk4::Justification::Left => "left",
                        gtk4::Justification::Center => "center",
                        gtk4::Justification::Right => "right",
                        gtk4::Justification::Fill => "justify",
                    };
                    props.push_attribute(("fo:text-align", align));
                }
            }

            if let Some(margin) = tag.property_value("left-margin") {
                if let Ok(m) = margin.get::<i32>() {
                    props.push_attribute(("fo:margin-left", &format!("{}pt", m as f64 / 1024.0)));
                }
            }

            writer.write_event(Event::Start(props))?;
            writer.write_event(Event::End(BytesEnd::new("style:paragraph-properties")))?;
            writer.write_event(Event::End(BytesEnd::new("style:style")))?;

            glib::Continue(true)
        });

        writer.write_event(Event::End(BytesEnd::new("office:automatic-styles")))?;
        Ok(())
    }

    fn write_paragraphs(&self, writer: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), anyhow::Error> {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();

        let mut iter = start;
        while iter < end {
            let line_start = iter.clone();
            line_start.set_line_offset(0);
            let line_end = iter.clone();
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }

            let text = self.buffer.text(&line_start, &line_end, false);

            // Determine if heading or paragraph
            let is_heading = false; // TODO: detect from tags
            let tag_name = if is_heading { "text:h" } else { "text:p" };
            let mut elem = BytesStart::new(tag_name);
            elem.push_attribute(("text:style-name", "Standard"));

            writer.write_event(Event::Start(elem))?;
            writer.write_event(Event::Text(BytesText::new(&text)))?;
            writer.write_event(Event::End(BytesEnd::new(tag_name)))?;

            if !iter.forward_line() { break; }
        }

        Ok(())
    }

    fn generate_odt_styles(&self) -> Result<String, anyhow::Error> {
        // Minimal styles.xml with default styles
        Ok(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                        xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
                        xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
                        xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
                        office:version="1.2">
  <office:font-face-decls/>
  <office:styles>
    <style:style style:name="Standard" style:family="paragraph" style:class="text">
      <style:paragraph-properties fo:margin-top="0cm" fo:margin-bottom="0.212cm" fo:line-height="115%"/>
      <style:text-properties fo:font-family="Noto Serif" fo:font-size="12pt" style:font-family-generic="roman"/>
    </style:style>
    <style:style style:name="Heading_20_1" style:family="paragraph" style:parent-style-name="Standard" style:class="text" style:next-style-name="Standard">
      <style:paragraph-properties fo:margin-top="0.423cm" fo:margin-bottom="0.212cm" fo:line-height="115%"/>
      <style:text-properties fo:font-family="Noto Serif" fo:font-size="24pt" fo:font-weight="bold" style:font-family-generic="roman"/>
    </style:style>
  </office:styles>
  <office:automatic-styles/>
</office:document-styles>"#.to_string())
    }

    fn generate_odt_meta(&self) -> Result<String, anyhow::Error> {
        let title = self.title.read();
        Ok(format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                      xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"
                      xmlns:dc="http://purl.org/dc/elements/1.1/"
                      office:version="1.2">
  <office:meta>
    <meta:generator>Office Suite Writer</meta:generator>
    <dc:title>{}</dc:title>
    <meta:creation-date>{}</meta:creation-date>
    <dc:date>{}</dc:date>
    <meta:editing-cycles>1</meta:editing-cycles>
    <meta:editing-duration>PT0H0M0S</meta:editing-duration>
  </office:meta>
</office:document-meta>"#,
            title,
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S"),
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S")
        ))
    }

    fn generate_odt_manifest(&self) -> Result<String, anyhow::Error> {
        Ok(r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">
  <manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/>
  <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="settings.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#.to_string())
    }

    fn generate_odt_settings(&self) -> Result<String, anyhow::Error> {
        Ok(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-settings xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                          xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"
                          office:version="1.2">
  <office:settings/>
</office:document-settings>"#.to_string())
    }
}

impl Default for WriterModel {
    fn default() -> Self {
        Self::new()
    }
}

impl Document for WriterModel {
    fn title(&self) -> String {
        self.title.read().clone()
    }

    fn document_type(&self) -> DocumentType {
        DocumentType::Writer
    }

    fn path(&self) -> Option<PathBuf> {
        self.path.read().clone()
    }

    fn set_path(&mut self, path: PathBuf) {
        *self.path.write() = Some(path.clone());
        *self.title.write() = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();
    }

    fn is_modified(&self) -> bool {
        *self.modified.read()
    }

    fn save(&mut self) -> Result<(), anyhow::Error> {
        if let Some(path) = self.path.read().clone() {
            if path.extension().and_then(|s| s.to_str()) == Some("odt") {
                self.save_odt(&path)?;
            } else {
                // Save as plain text for other extensions
                std::fs::write(&path, self.plain_text().as_bytes())?;
            }
            *self.modified.write() = false;
            Ok(())
        } else {
            Err(anyhow::anyhow!("No path set for document"))
        }
    }

    fn save_as(&mut self, path: PathBuf) -> Result<(), anyhow::Error> {
        if path.extension().and_then(|s| s.to_str()) == Some("odt") {
            self.save_odt(&path)?;
        } else {
            std::fs::write(&path, self.plain_text().as_bytes())?;
        }
        self.set_path(path);
        *self.modified.write() = false;
        Ok(())
    }

    fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        // TODO: Use pango/cairo to render to PDF
        Err(anyhow::anyhow!("PDF export not implemented"))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Format types for commands
#[derive(Debug, Clone)]
pub enum FormatType {
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Superscript,
    Subscript,
    FontFamily(String),
    FontSize(f64),
    ForegroundColor(String),
    BackgroundColor(String),
    Alignment(gtk4::Justification),
    List(String), // list style name
}

impl FormatType {
    pub fn tag_name(&self) -> &'static str {
        match self {
            FormatType::Bold => "bold",
            FormatType::Italic => "italic",
            FormatType::Underline => "underline",
            FormatType::Strikethrough => "strikethrough",
            FormatType::Superscript => "superscript",
            FormatType::Subscript => "subscript",
            FormatType::Alignment(_) => "alignment",
            FormatType::List(_) => "list",
            _ => "custom",
        }
    }
}