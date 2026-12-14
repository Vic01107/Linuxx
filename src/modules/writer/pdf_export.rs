use crate::modules::writer::model::WriterModel;
use cairo::{PdfSurface, Context as CairoContext};
use pangocairo::{Context as PangoContext, functions as pangocairo_functions};
use pango::{FontDescription, Layout, Alignment, WrapMode, AttrList, Attribute, Weight, Style, Underline, Strikethrough, FontDescription as PangoFontDescription};
use gtk4::{TextIter, TextTag};
use glib::Value;
use std::path::Path;
use std::sync::Arc;
use anyhow::Result;

/// Page size in points (1 point = 1/72 inch)
const PAGE_WIDTH_PT: f64 = 595.28;  // A4 width
const PAGE_HEIGHT_PT: f64 = 841.89; // A4 height
const MARGIN_PT: f64 = 72.0;        // 1 inch margins
const CONTENT_WIDTH_PT: f64 = PAGE_WIDTH_PT - 2.0 * MARGIN_PT;

/// Writer PDF Exporter - uses Cairo + PangoCairo to render TextBuffer to PDF
pub struct WriterPdfExporter {
    model: Arc<WriterModel>,
    surface: PdfSurface,
    cairo_context: CairoContext,
    pango_context: PangoContext,
    current_y: f64,
    page_number: u32,
}

impl WriterPdfExporter {
    /// Create a new PDF exporter for the given model and output path
    pub fn new(model: Arc<WriterModel>, output_path: &Path) -> Result<Self> {
        // Create PDF surface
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
            current_y: MARGIN_PT,
            page_number: 1,
        })
    }

    /// Export the document to PDF
    pub fn export(&mut self) -> Result<()> {
        self.render_document()?;
        self.surface.finish()
            .map_err(|e| anyhow::anyhow!("Failed to finish PDF surface: {}", e))?;
        Ok(())
    }

    /// Render the entire document
    fn render_document(&mut self) -> Result<()> {
        let buffer = self.model.buffer();
        let start = buffer.start_iter();
        let end = buffer.end_iter();

        let mut iter = start;
        while iter < end {
            // Get paragraph bounds
            let para_start = iter.clone();
            para_start.set_line_offset(0);
            let para_end = iter.clone();
            if !para_end.ends_line() {
                para_end.forward_to_line_end();
            }

            // Check if we need a new page
            if self.current_y > MARGIN_PT && self.needs_new_page(&para_start, &para_end)? {
                self.new_page();
            }

            // Render paragraph
            self.render_paragraph(&para_start, &para_end)?;

            // Move to next line
            if !iter.forward_line() { break; }
        }

        Ok(())
    }

    /// Check if paragraph needs a new page
    fn needs_new_page(&self, start: &TextIter, end: &TextIter) -> Result<bool> {
        // Create a temporary layout to measure height
        let layout = self.create_layout_for_range(start, end)?;
        let (_width, height) = layout.size();
        let height_pt = height as f64 / 1024.0; // Pango units to points

        Ok(self.current_y + height_pt > PAGE_HEIGHT_PT - MARGIN_PT)
    }

    /// Create a new page
    fn new_page(&mut self) {
        self.surface.show_page();
        self.page_number += 1;
        self.current_y = MARGIN_PT;
    }

    /// Render a single paragraph
    fn render_paragraph(&mut self, start: &TextIter, end: &TextIter) -> Result<()> {
        let layout = self.create_layout_for_range(start, end)?;

        // Set layout width
        layout.set_width((CONTENT_WIDTH_PT * 1024.0) as i32); // Convert to Pango units
        layout.set_wrap(WrapMode::WordChar);

        // Get paragraph alignment
        let alignment = self.get_paragraph_alignment(start);
        layout.set_alignment(alignment);

        // Render layout
        self.cairo_context.save()?;
        self.cairo_context.translate(MARGIN_PT, self.current_y);
        pangocairo_functions::show_layout(&self.cairo_context, &layout);
        self.cairo_context.restore()?;

        // Update Y position
        let (_width, height) = layout.size();
        self.current_y += height as f64 / 1024.0; // Pango units to points

        // Add paragraph spacing
        self.current_y += 6.0; // 6pt spacing after paragraph

        Ok(())
    }

    /// Create Pango layout for a text range with all formatting
    fn create_layout_for_range(&self, start: &TextIter, end: &TextIter) -> Result<Layout> {
        let layout = Layout::new(&self.pango_context);

        // Get text
        let text = self.model.buffer().text(start, end, false);
        layout.set_text(&text);

        // Apply tags as Pango attributes
        let attr_list = self.collect_attributes(start, end)?;
        if !attr_list.is_empty() {
            layout.set_attributes(Some(&attr_list));
        }

        Ok(layout)
    }

    /// Collect all Pango attributes from TextTags in the range
    fn collect_attributes(&self, start: &TextIter, end: &TextIter) -> Result<AttrList> {
        let attr_list = AttrList::new();
        let tag_table = self.model.buffer().tag_table();

        // Iterate through all tags in the table and check if they apply to this range
        tag_table.foreach(|tag| {
            // Check if tag applies to any part of the range
            let mut iter = start.clone();
            let mut has_tag = false;

            // Check at start
            if iter.has_tag(&tag) {
                has_tag = true;
            } else {
                // Check a few positions in the range
                for _ in 0..10 {
                    if iter >= end { break; }
                    if iter.has_tag(&tag) {
                        has_tag = true;
                        break;
                    }
                    if !iter.forward_char() { break; }
                }
            }

            if has_tag {
                if let Some(attributes) = self.tag_to_attributes(&tag, start, end) {
                    for attr in attributes {
                        attr_list.insert(attr);
                    }
                }
            }
            glib::Continue(true)
        });

        Ok(attr_list)
    }

    /// Convert a TextTag to Pango attributes
    fn tag_to_attributes(&self, tag: &TextTag, start: &TextIter, end: &TextIter) -> Option<Vec<Attribute>> {
        let mut attributes = Vec::new();
        let range_start = start.offset() as u32;
        let range_end = end.offset() as u32;

        // Font family
        if let Some(family) = tag.property_value("family") {
            if let Ok(f) = family.get::<String>() {
                let desc = FontDescription::new();
                desc.set_family(&f);
                attributes.push(Attribute::new_font_desc(&desc, range_start, range_end));
            }
        }

        // Font size
        if let Some(size) = tag.property_value("size") {
            if let Ok(s) = size.get::<i32>() {
                attributes.push(Attribute::new_size(s, range_start, range_end));
            }
        }

        // Weight (bold)
        if let Some(weight) = tag.property_value("weight") {
            if let Ok(w) = weight.get::<i32>() {
                let pango_weight = match w {
                    700..=1000 => pango::Weight::Bold,
                    _ => pango::Weight::Normal,
                };
                attributes.push(Attribute::new_weight(pango_weight, range_start, range_end));
            }
        }

        // Style (italic)
        if let Some(style) = tag.property_value("style") {
            if let Ok(s) = style.get::<pango::Style>() {
                attributes.push(Attribute::new_style(s, range_start, range_end));
            }
        }

        // Underline
        if let Some(underline) = tag.property_value("underline") {
            if let Ok(u) = underline.get::<pango::Underline>() {
                if u != pango::Underline::None {
                    attributes.push(Attribute::new_underline(u, range_start, range_end));
                }
            }
        }

        // Strikethrough
        if let Some(strike) = tag.property_value("strikethrough") {
            if let Ok(s) = strike.get::<bool>() {
                if s {
                    attributes.push(Attribute::new_strikethrough(true, range_start, range_end));
                }
            }
        }

        // Foreground color
        if let Some(fg) = tag.property_value("foreground") {
            if let Ok(c) = fg.get::<String>() {
                if let Some(color) = self.parse_color(&c) {
                    attributes.push(Attribute::new_foreground(color.0, color.1, color.2, range_start, range_end));
                }
            }
        }

        // Background color
        if let Some(bg) = tag.property_value("background") {
            if let Ok(c) = bg.get::<String>() {
                if let Some(color) = self.parse_color(&c) {
                    attributes.push(Attribute::new_background(color.0, color.1, color.2, range_start, range_end));
                }
            }
        }

        // Rise (superscript/subscript)
        if let Some(rise) = tag.property_value("rise") {
            if let Ok(r) = rise.get::<i32>() {
                if r != 0 {
                    attributes.push(Attribute::new_rise(r, range_start, range_end));
                }
            }
        }

        if attributes.is_empty() {
            None
        } else {
            Some(attributes)
        }
    }

    /// Parse CSS color string to RGB (0-65535)
    fn parse_color(&self, color: &str) -> Option<(u16, u16, u16)> {
        if color.starts_with('#') {
            let hex = &color[1..];
            if hex.len() == 6 {
                let r = u16::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u16::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u16::from_str_radix(&hex[4..6], 16).ok()?;
                // Convert 0-255 to 0-65535
                return Some((r * 257, g * 257, b * 257));
            }
        }
        // Named colors - simplified
        match color.to_lowercase().as_str() {
            "black" => Some((0, 0, 0)),
            "white" => Some((65535, 65535, 65535)),
            "red" => Some((65535, 0, 0)),
            "green" => Some((0, 65535, 0)),
            "blue" => Some((0, 0, 65535)),
            _ => None,
        }
    }

    /// Get paragraph alignment from tags
    fn get_paragraph_alignment(&self, start: &TextIter) -> Alignment {
        // Get the paragraph bounds
        let para_start = start.clone();
        para_start.set_line_offset(0);
        let para_end = start.clone();
        if !para_end.ends_line() {
            para_end.forward_to_line_end();
        }

        // Get tags applied to the paragraph start by checking tag table
        let tag_table = self.model.buffer().tag_table();
        let mut alignment = Alignment::Left;

        tag_table.foreach(|tag| {
            // Check if this tag applies to the paragraph
            if para_start.has_tag(&tag) {
                if let Some(just) = tag.property_value("justification") {
                    if let Ok(j) = just.get::<gtk4::Justification>() {
                        alignment = match j {
                            gtk4::Justification::Left => Alignment::Left,
                            gtk4::Justification::Center => Alignment::Center,
                            gtk4::Justification::Right => Alignment::Right,
                            gtk4::Justification::Fill => Alignment::Left, // Justify not directly supported in Pango
                        };
                    }
                }
            }
            glib::Continue(true)
        });

        alignment
    }
}

/// Public API function to export WriterModel to PDF
pub fn export_writer_to_pdf(model: Arc<WriterModel>, output_path: &Path) -> Result<()> {
    let mut exporter = WriterPdfExporter::new(model, output_path)?;
    exporter.export()
}
