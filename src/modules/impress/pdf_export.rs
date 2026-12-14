use crate::modules::impress::model::{ImpressModel, Slide, SlideObject, TextAlignment, ShapeType, ConnectorStyle, SlideBackground, Gradient, GradientType, GradientStop, PatternFill, PatternType, TableCell};
use cairo::{PdfSurface, Context as CairoContext};
use pangocairo::{Context as PangoContext, functions as pangocairo_functions};
use pango::{FontDescription, Layout, Alignment as PangoAlignment, WrapMode, AttrList, Attribute, Weight, Style};
use std::path::Path;
use std::sync::Arc;
use anyhow::Result;

/// Page size in points (1 point = 1/72 inch) - default to 16:9 widescreen
const DEFAULT_PAGE_WIDTH_PT: f64 = 960.0;  // 16:9 widescreen width (13.333")
const DEFAULT_PAGE_HEIGHT_PT: f64 = 540.0; // 16:9 widescreen height (7.5")
const MARGIN_PT: f64 = 36.0;               // 0.5 inch margins

/// Impress PDF Exporter - uses Cairo + PangoCairo to render slides to PDF
pub struct ImpressPdfExporter {
    model: Arc<ImpressModel>,
    surface: PdfSurface,
    cairo_context: CairoContext,
    pango_context: PangoContext,
    page_width: f64,
    page_height: f64,
    current_page: u32,
}

impl ImpressPdfExporter {
    /// Create a new PDF exporter for the given model and output path
    pub fn new(model: Arc<ImpressModel>, output_path: &Path) -> Result<Self> {
        let (page_width, page_height) = model.slide_size();

        // Create PDF surface
        let surface = PdfSurface::new(page_width, page_height, output_path)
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
            page_width,
            page_height,
            current_page: 1,
        })
    }

    /// Export the document to PDF
    pub fn export(&mut self) -> Result\<()> {
        self.render_all_slides()?;
        self.surface.finish()
            .map_err(|e| anyhow::anyhow!("Failed to finish PDF surface: {}", e))?;
        Ok(())
    }

    /// Render all slides
    fn render_all_slides(&mut self) -> Result\<()> {
        let slides = self.model.slides();
        for slide in slides {
            self.render_slide(&slide)?;
        }
        Ok(())
    }

    /// Render a single slide
    fn render_slide(&mut self, slide: &Arc<Slide>) -> Result\<()> {
        if self.current_page > 1 {
            self.surface.show_page();
        }
        self.current_page += 1;

        self.cairo_context.save()?;
        self.cairo_context.translate(MARGIN_PT, MARGIN_PT);

        // Calculate available area
        let available_width = self.page_width - 2.0 * MARGIN_PT;
        let available_height = self.page_height - 2.0 * MARGIN_PT;

        // Scale slide to fit page while maintaining aspect ratio
        let slide_width = slide.size.0;
        let slide_height = slide.size.1;
        let scale_x = available_width / slide_width;
        let scale_y = available_height / slide_height;
        let scale = scale_x.min(scale_y);

        let scaled_width = slide_width * scale;
        let scaled_height = slide_height * scale;
        let offset_x = (available_width - scaled_width) / 2.0;
        let offset_y = (available_height - scaled_height) / 2.0;

        self.cairo_context.translate(offset_x, offset_y);
        self.cairo_context.scale(scale, scale);

        // Draw slide background
        self.draw_slide_background(slide)?;

        // Draw all objects in Z-order
        for obj in slide.objects_in_z_order() {
            self.draw_object(obj.as_ref())?;
        }

        self.cairo_context.restore()?;
        Ok(())
    }

    /// Draw slide background
    fn draw_slide_background(&self, slide: &Slide) -> Result\<()> {
        let bg = slide.background();
        let slide_w = slide.size.0;
        let slide_h = slide.size.1;

        // Check for gradient
        if let Some(gradient) = &bg.gradient {
            self.draw_gradient_background(slide_w, slide_h, gradient)?;
        }
        // Check for pattern fill
        else if let Some(pattern) = &bg.pattern {
            self.draw_pattern_background(slide_w, slide_h, pattern)?;
        }
        // Check for image background
        else if let Some(image_data) = &bg.image_data {
            // Could load image from data - placeholder for now
            self.draw_solid_background(slide_w, slide_h, &bg.color)?;
        }
        // Solid color background
        else {
            self.draw_solid_background(slide_w, slide_h, &bg.color)?;
        }

        Ok(())
    }

    /// Draw solid color background
    fn draw_solid_background(&self, width: f64, height: f64, color: &Option<String>) -> Result\<()> {
        let (r, g, b) = color.as_ref()
            .and_then(|c| self.parse_color(c))
            .unwrap_or((1.0, 1.0, 1.0)); // Default white

        self.cairo_context.set_source_rgb(r, g, b);
        self.cairo_context.rectangle(0.0, 0.0, width, height);
        self.cairo_context.fill()?;
        Ok(())
    }

    /// Draw gradient background
    fn draw_gradient_background(&self, width: f64, height: f64, gradient: &Gradient) -> Result\<()> {
        if gradient.stops.len() < 2 {
            return Ok(());
        }

        let (x1, y1, x2, y2) = match gradient.gradient_type {
            GradientType::Linear => {
                let angle = gradient.angle.to_radians();
                let dx = angle.cos() * width;
                let dy = angle.sin() * height;
                (width / 2.0 - dx / 2.0, height / 2.0 - dy / 2.0, width / 2.0 + dx / 2.0, height / 2.0 + dy / 2.0)
            }
            GradientType::Radial => {
                // Radial gradient from center
                (width / 2.0, height / 2.0, width / 2.0, height / 2.0)
            }
        };

        let pattern = match gradient.gradient_type {
            GradientType::Linear => cairo::LinearGradient::new(x1, y1, x2, y2),
            GradientType::Radial => {
                let r = width.min(height) / 2.0;
                cairo::RadialGradient::new(x1, y1, 0.0, x2, y2, r)
            }
        };

        for stop in &gradient.stops {
            if let Some((r, g, b)) = self.parse_color(&stop.color) {
                pattern.add_color_stop_rgb(stop.position as f64, r, g, b);
            }
        }

        self.cairo_context.set_source(pattern);
        self.cairo_context.rectangle(0.0, 0.0, width, height);
        self.cairo_context.fill()?;
        Ok(())
    }

    /// Draw pattern background
    fn draw_pattern_background(&self, width: f64, height: f64, pattern: &PatternFill) -> Result\<()> {
        let (fg_r, fg_g, fg_b) = self.parse_color(&pattern.foreground).unwrap_or((0.0, 0.0, 0.0));
        let (bg_r, bg_g, bg_b) = self.parse_color(&pattern.background).unwrap_or((1.0, 1.0, 1.0));

        // Base color
        self.cairo_context.set_source_rgb(bg_r, bg_g, bg_b);
        self.cairo_context.rectangle(0.0, 0.0, width, height);
        self.cairo_context.fill()?;

        // Draw pattern - simplified
        self.cairo_context.set_source_rgba(fg_r, fg_g, fg_b, 0.3);
        self.cairo_context.set_line_width(1.0);

        let spacing = 20.0;
        match pattern.pattern_type {
            PatternType::HorizontalStripe => {
                let mut y = 0.0;
                while y < height {
                    self.cairo_context.move_to(0.0, y);
                    self.cairo_context.line_to(width, y);
                    y += spacing;
                }
            }
            PatternType::VerticalStripe => {
                let mut x = 0.0;
                while x < width {
                    self.cairo_context.move_to(x, 0.0);
                    self.cairo_context.line_to(x, height);
                    x += spacing;
                }
            }
            PatternType::DiagonalStripe => {
                let mut offset = -height;
                while offset < width + height {
                    self.cairo_context.move_to(offset, 0.0);
                    self.cairo_context.line_to(offset + height, height);
                    offset += spacing * 2.0;
                }
            }
            PatternType::Crosshatch => {
                let mut x = 0.0;
                while x < width {
                    self.cairo_context.move_to(x, 0.0);
                    self.cairo_context.line_to(x, height);
                    x += spacing;
                }
                let mut y = 0.0;
                while y < height {
                    self.cairo_context.move_to(0.0, y);
                    self.cairo_context.line_to(width, y);
                    y += spacing;
                }
            }
            PatternType::Dots => {
                let mut x = spacing / 2.0;
                while x < width {
                    let mut y = spacing / 2.0;
                    while y < height {
                        self.cairo_context.arc(x, y, 2.0, 0.0, 2.0 * std::f64::consts::PI);
                        y += spacing;
                    }
                    x += spacing;
                }
            }
            PatternType::Grid => {
                let mut x = 0.0;
                while x < width {
                    self.cairo_context.move_to(x, 0.0);
                    self.cairo_context.line_to(x, height);
                    x += spacing;
                }
                let mut y = 0.0;
                while y < height {
                    self.cairo_context.move_to(0.0, y);
                    self.cairo_context.line_to(width, y);
                    y += spacing;
                }
            }
            PatternType::Solid => {}
        }
        self.cairo_context.stroke()?;
        Ok(())
    }

    /// Draw a slide object
    fn draw_object(&self, obj: &SlideObject) -> Result\<()> {
        match obj {
            SlideObject::TextBox { x, y, width, height, content, font_size, font_family, bold, italic, color, alignment, .. } => {
                self.draw_text_box(*x, *y, *width, *height, content, *font_size, font_family, *bold, *italic, color, *alignment)?;
            }
            SlideObject::Shape { x, y, width, height, shape_type, fill_color, stroke_color, stroke_width, rotation, .. } => {
                self.draw_shape(*x, *y, *width, *height, *shape_type, fill_color, stroke_color, *stroke_width, *rotation)?;
            }
            SlideObject::Image { x, y, width, height, .. } => {
                self.draw_image_placeholder(*x, *y, *width, *height)?;
            }
            SlideObject::Table { x, y, width, height, rows, cols, cells, .. } => {
                self.draw_table(*x, *y, *width, *height, *rows, *cols, cells)?;
            }
            SlideObject::Connector { start, end, stroke_color, stroke_width, style, .. } => {
                self.draw_connector(start, end, stroke_color, *stroke_width, *style)?;
            }
        }
        Ok(())
    }

    /// Draw text box
    fn draw_text_box(&self, x: f64, y: f64, width: f64, height: f64, content: &str, font_size: f64, font_family: &str, bold: bool, italic: bool, color: &str, alignment: TextAlignment) -> Result\<()> {
        let layout = Layout::new(&self.pango_context);
        let desc = FontDescription::new();
        desc.set_family(font_family);
        desc.set_size((font_size * pango::SCALE as f64) as i32);
        if bold { desc.set_weight(Weight::Bold); }
        if italic { desc.set_style(Style::Italic); }
        layout.set_font_description(Some(&desc));

        let pango_align = match alignment {
            TextAlignment::Left => PangoAlignment::Left,
            TextAlignment::Center => PangoAlignment::Center,
            TextAlignment::Right => PangoAlignment::Right,
            TextAlignment::Justify => PangoAlignment::Left, // Justify not fully supported
        };
        layout.set_alignment(pango_align);
        layout.set_width((width * pango::SCALE as f64) as i32);
        layout.set_wrap(WrapMode::WordChar);
        layout.set_text(content);

        // Apply color
        if let Some((r, g, b)) = self.parse_color(color) {
            let attr_list = AttrList::new();
            attr_list.insert(Attribute::new_foreground(r, g, b, 0, content.len() as u32));
            layout.set_attributes(Some(&attr_list));
        }

        self.cairo_context.save()?;
        self.cairo_context.translate(x, y);

        // Calculate vertical centering
        let (_, text_height) = layout.size();
        let text_y = (height - text_height as f64 / pango::SCALE as f64) / 2.0;
        self.cairo_context.move_to(0.0, text_y.max(0.0));

        pangocairo_functions::show_layout(&self.cairo_context, &layout);
        self.cairo_context.restore()?;
        Ok(())
    }

    /// Draw shape
    fn draw_shape(&self, x: f64, y: f64, width: f64, height: f64, shape_type: ShapeType, fill_color: &Option<String>, stroke_color: &Option<String>, stroke_width: f64, rotation: f64) -> Result\<()> {
        self.cairo_context.save()?;
        self.cairo_context.translate(x + width / 2.0, y + height / 2.0);
        self.cairo_context.rotate(rotation);
        self.cairo_context.translate(-width / 2.0, -height / 2.0);

        // Fill
        if let Some(fill) = fill_color {
            if let Some((r, g, b)) = self.parse_color(fill) {
                self.cairo_context.set_source_rgb(r, g, b);
                Self::draw_shape_path_static(&self.cairo_context, shape_type, 0.0, 0.0, width, height);
                self.cairo_context.fill_preserve()?;
            }
        }

        // Stroke
        if let Some(stroke) = stroke_color {
            if let Some((r, g, b)) = self.parse_color(stroke) {
                self.cairo_context.set_source_rgb(r, g, b);
            }
            self.cairo_context.set_line_width(stroke_width);
        } else if fill_color.is_none() {
            self.cairo_context.set_source_rgb(0.0, 0.0, 0.0);
            self.cairo_context.set_line_width(1.0);
        } else {
            self.cairo_context.restore()?;
            return Ok(());
        }

        Self::draw_shape_path_static(&self.cairo_context, shape_type, 0.0, 0.0, width, height);
        self.cairo_context.stroke()?;

        self.cairo_context.restore()?;
        Ok(())
    }

    /// Draw shape path (static method for use without self)
    fn draw_shape_path_static(cr: &CairoContext, shape_type: ShapeType, x: f64, y: f64, width: f64, height: f64) {
        match shape_type {
            ShapeType::Rectangle => {
                cr.rectangle(x, y, width, height);
            }
            ShapeType::RoundedRectangle => {
                let radius = 10.0_f64.min(width.min(height) / 4.0);
                cr.move_to(x + radius, y);
                cr.line_to(x + width - radius, y);
                cr.arc(x + width - radius, y + radius, radius, -std::f64::consts::FRAC_PI_2, 0.0);
                cr.line_to(x + width, y + height - radius);
                cr.arc(x + width - radius, y + height - radius, radius, 0.0, std::f64::consts::FRAC_PI_2);
                cr.line_to(x + radius, y + height);
                cr.arc(x + radius, y + height - radius, radius, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
                cr.line_to(x, y + radius);
                cr.arc(x + radius, y + radius, radius, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
                cr.close_path();
            }
            ShapeType::Ellipse => {
                cr.save().ok();
                cr.translate(x + width/2.0, y + height/2.0);
                cr.scale(width/2.0, height/2.0);
                cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * std::f64::consts::PI);
                cr.restore().ok();
            }
            ShapeType::Line => {
                cr.move_to(x, y + height/2.0);
                cr.line_to(x + width, y + height/2.0);
            }
            ShapeType::Arrow => {
                cr.move_to(x, y + height/2.0);
                cr.line_to(x + width - 15.0, y + height/2.0);
                cr.line_to(x + width - 15.0, y);
                cr.line_to(x + width, y + height/2.0);
                cr.line_to(x + width - 15.0, y + height);
                cr.line_to(x + width - 15.0, y + height/2.0);
                cr.close_path();
            }
            ShapeType::Triangle => {
                cr.move_to(x + width/2.0, y);
                cr.line_to(x + width, y + height);
                cr.line_to(x, y + height);
                cr.close_path();
            }
            ShapeType::Diamond => {
                cr.move_to(x + width/2.0, y);
                cr.line_to(x + width, y + height/2.0);
                cr.line_to(x + width/2.0, y + height);
                cr.line_to(x, y + height/2.0);
                cr.close_path();
            }
            ShapeType::Star => {
                let cx = x + width/2.0;
                let cy = y + height/2.0;
                let r1 = width/2.0;
                let r2 = width/4.0;
                for i in 0..10 {
                    let angle = i as f64 * std::f64::consts::PI / 5.0 - std::f64::consts::FRAC_PI_2;
                    let r = if i % 2 == 0 { r1 } else { r2 };
                    let px = cx + r * angle.cos();
                    let py = cy + r * angle.sin();
                    if i == 0 { cr.move_to(px, py); } else { cr.line_to(px, py); }
                }
                cr.close_path();
            }
            ShapeType::Hexagon => {
                let cx = x + width/2.0;
                let cy = y + height/2.0;
                let r = width/2.0.min(height/2.0);
                for i in 0..6 {
                    let angle = i as f64 * std::f64::consts::PI / 3.0 - std::f64::consts::FRAC_PI_2;
                    let px = cx + r * angle.cos();
                    let py = cy + r * angle.sin();
                    if i == 0 { cr.move_to(px, py); } else { cr.line_to(px, py); }
                }
                cr.close_path();
            }
            ShapeType::Cloud => {
                let cx = x + width/2.0;
                let cy = y + height/2.0;
                let r = width/2.0.min(height/2.0);
                cr.move_to(cx, cy - r);
                for i in 1..8 {
                    let angle = i as f64 * 2.0 * std::f64::consts::PI / 7.0 - std::f64::consts::FRAC_PI_2;
                    let px = cx + r * angle.cos();
                    let py = cy + r * angle.sin() * 0.7;
                    cr.line_to(px, py);
                }
                cr.close_path();
            }
            _ => {
                cr.rectangle(x, y, width, height);
            }
        }
    }

    /// Draw image placeholder
    fn draw_image_placeholder(&self, x: f64, y: f64, width: f64, height: f64) -> Result\<()> {
        self.cairo_context.set_source_rgb(0.9, 0.9, 0.9);
        self.cairo_context.rectangle(x, y, width, height);
        self.cairo_context.fill_preserve()?;
        self.cairo_context.set_source_rgb(0.5, 0.5, 0.5);
        self.cairo_context.set_line_width(1.0);
        self.cairo_context.stroke()?;

        // Draw diagonal lines to indicate image placeholder
        self.cairo_context.move_to(x, y);
        self.cairo_context.line_to(x + width, y + height);
        self.cairo_context.move_to(x + width, y);
        self.cairo_context.line_to(x, y + height);
        self.cairo_context.stroke()?;
        Ok(())
    }

    /// Draw table
    fn draw_table(&self, x: f64, y: f64, width: f64, height: f64, rows: u32, cols: u32, cells: &[Vec<TableCell>]) -> Result\<()> {
        let cell_w = width / cols as f64;
        let cell_h = height / rows as f64;

        let layout = Layout::new(&self.pango_context);

        for row in 0..rows {
            for col in 0..cols {
                let cx = x + col as f64 * cell_w;
                let cy = y + row as f64 * cell_h;

                // Cell border
                self.cairo_context.set_source_rgb(0.8, 0.8, 0.8);
                self.cairo_context.set_line_width(0.5);
                self.cairo_context.rectangle(cx, cy, cell_w, cell_h);
                self.cairo_context.stroke()?;

                // Cell background
                let idx = (row * cols + col) as usize;
                if idx < cells.len() {
                    let cell = &cells[idx];
                    if let Some(bg) = &cell.bg_color {
                        if let Some((r, g, b)) = self.parse_color(bg) {
                            self.cairo_context.set_source_rgb(r, g, b);
                            self.cairo_context.rectangle(cx + 0.5, cy + 0.5, cell_w - 1.0, cell_h - 1.0);
                            self.cairo_context.fill()?;
                        }
                    }

                    // Cell text
                    if !cell.text.is_empty() {
                        let desc = FontDescription::new();
                        desc.set_family("Sans");
                        desc.set_size((cell.font_size.max(8.0) * pango::SCALE as f64) as i32);
                        if cell.bold { desc.set_weight(Weight::Bold); }
                        if cell.italic { desc.set_style(Style::Italic); }
                        layout.set_font_description(Some(&desc));

                        let pango_align = match cell.alignment {
                            TextAlignment::Left => PangoAlignment::Left,
                            TextAlignment::Center => PangoAlignment::Center,
                            TextAlignment::Right => PangoAlignment::Right,
                            TextAlignment::Justify => PangoAlignment::Left,
                        };
                        layout.set_alignment(pango_align);
                        layout.set_width(((cell_w - 4.0) * pango::SCALE as f64).max(1.0) as i32);
                        layout.set_wrap(WrapMode::WordChar);
                        layout.set_text(&cell.text);

                        // Text color
                        if let Some((r, g, b)) = self.parse_color(&cell.color) {
                            let attr_list = AttrList::new();
                            attr_list.insert(Attribute::new_foreground(r, g, b, 0, cell.text.len() as u32));
                            layout.set_attributes(Some(&attr_list));
                        } else {
                            layout.set_attributes(None::<&AttrList>);
                        }

                        self.cairo_context.save()?;
                        let (_, text_height) = layout.size();
                        let text_y = cy + (cell_h - text_height as f64 / pango::SCALE as f64) / 2.0;
                        self.cairo_context.translate(cx + 2.0, text_y);
                        pangocairo_functions::show_layout(&self.cairo_context, &layout);
                        self.cairo_context.restore()?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Draw connector
    fn draw_connector(&self, start: &crate::modules::impress::model::ConnectorPoint, end: &crate::modules::impress::model::ConnectorPoint, stroke_color: &str, stroke_width: f64, style: ConnectorStyle) -> Result\<()> {
        if let Some((r, g, b)) = self.parse_color(stroke_color) {
            self.cairo_context.set_source_rgb(r, g, b);
        } else {
            self.cairo_context.set_source_rgb(0.0, 0.0, 0.0);
        }
        self.cairo_context.set_line_width(stroke_width);

        match style {
            ConnectorStyle::Straight => {
                self.cairo_context.move_to(start.x, start.y);
                self.cairo_context.line_to(end.x, end.y);
            }
            ConnectorStyle::Elbow => {
                let mid_x = (start.x + end.x) / 2.0;
                self.cairo_context.move_to(start.x, start.y);
                self.cairo_context.line_to(mid_x, start.y);
                self.cairo_context.line_to(mid_x, end.y);
                self.cairo_context.line_to(end.x, end.y);
            }
            ConnectorStyle::Curved => {
                let ctrl_x = (start.x + end.x) / 2.0;
                let ctrl_y = (start.y + end.y) / 2.0;
                self.cairo_context.move_to(start.x, start.y);
                self.cairo_context.curve_to(ctrl_x, start.y, ctrl_x, end.y, end.x, end.y);
            }
        }
        self.cairo_context.stroke()?;

        // Draw arrowhead at end
        let angle = (end.y - start.y).atan2(end.x - start.x);
        let arrow_size = 10.0;
        self.cairo_context.move_to(end.x, end.y);
        self.cairo_context.line_to(
            end.x - arrow_size * (angle + 0.5).cos(),
            end.y - arrow_size * (angle + 0.5).sin()
        );
        self.cairo_context.move_to(end.x, end.y);
        self.cairo_context.line_to(
            end.x - arrow_size * (angle - 0.5).cos(),
            end.y - arrow_size * (angle - 0.5).sin()
        );
        self.cairo_context.stroke()?;
        Ok(())
    }

    /// Parse CSS color string to RGB (0.0-1.0)
    fn parse_color(&self, color: &str) -> Option\<(f64, f64, f64)\> {
        let color = color.trim_start_matches('#');
        if color.len() == 6 {
            let r = u8::from_str_radix(&color[0..2], 16).ok()?;
            let g = u8::from_str_radix(&color[2..4], 16).ok()?;
            let b = u8::from_str_radix(&color[4..6], 16).ok()?;
            return Some((r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0));
        } else if color.len() == 8 {
            let r = u8::from_str_radix(&color[0..2], 16).ok()?;
            let g = u8::from_str_radix(&color[2..4], 16).ok()?;
            let b = u8::from_str_radix(&color[4..6], 16).ok()?;
            let a = u8::from_str_radix(&color[6..8], 16).ok()?;
            return Some((r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0));
        }
        match color.to_lowercase().as_str() {
            "black" => Some((0.0, 0.0, 0.0)),
            "white" => Some((1.0, 1.0, 1.0)),
            "red" => Some((1.0, 0.0, 0.0)),
            "green" => Some((0.0, 1.0, 0.0)),
            "blue" => Some((0.0, 0.0, 1.0)),
            "gray" | "grey" => Some((0.5, 0.5, 0.5)),
            _ => None,
        }
    }
}

/// Public API function to export ImpressModel to PDF
pub fn export_impress_to_pdf(model: Arc<ImpressModel>, output_path: &Path) -> Result\<()> {
    let mut exporter = ImpressPdfExporter::new(model, output_path)?;
    exporter.export()
}
