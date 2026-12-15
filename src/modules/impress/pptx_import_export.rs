#[cfg(feature = "pptx")]
use crate::modules::impress::model::{
    ImpressModel, Slide, SlideObject, SlideLayout, SlideBackground, ShapeType,
    TextAlignment, SlideSizePreset, ConnectorStyle, SlideTransition, TransitionType,
    PlaceholderType, ConnectorPoint, AttachmentSide, TableCell,
};
#[cfg(feature = "pptx")]
use pptx::{Document as PptxDocument, Slide as PptxSlide, Shape as PptxShape};
#[cfg(feature = "pptx")]
use std::path::Path;
#[cfg(feature = "pptx")]
use std::sync::Arc;
#[cfg(feature = "pptx")]
use anyhow::Result;

#[cfg(feature = "pptx")]
/// Import PPTX file into ImpressModel
pub fn import_pptx(path: &Path) -> Result<ImpressModel> {
    let document = PptxDocument::open(path)?;
    let mut model = ImpressModel::new();

    // Set slide size from presentation
    if let Some(slide_size) = document.slide_size() {
        model.set_slide_size(
            slide_size.width() as f64,
            slide_size.height() as f64,
        );
    }

    // Import slides
    for (index, pptx_slide) in document.slides().enumerate() {
        let slide = import_slide(pptx_slide, index)?;
        model.add_slide(slide);
    }

    // Import master slides
    for (index, master_slide) in document.slide_masters().enumerate() {
        let master = import_master_slide(master_slide, index)?;
        model.add_master_slide(master);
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

#[cfg(feature = "pptx")]
fn import_slide(pptx_slide: PptxSlide, index: usize) -> Result<Slide> {
    let mut slide = Slide::new(
        format!("Slide {}", index + 1),
        SlideLayout::Blank,
    );

    // Import shapes
    for shape in pptx_slide.shapes() {
        if let Some(obj) = import_shape(shape)? {
            slide.add_object(obj);
        }
    }

    // Import background
    if let Some(bg) = pptx_slide.background() {
        slide.background = import_background(bg)?;
    }

    // Import transition
    if let Some(transition) = pptx_slide.transition() {
        slide.transition = import_transition(transition);
    }

    Ok(slide)
}

#[cfg(feature = "pptx")]
fn import_shape(shape: PptxShape) -> Result<Option<SlideObject>> {
    use crate::modules::impress::model::ShapeType;
    use crate::modules::impress::model::ConnectorPoint;
    use crate::modules::impress::model::AttachmentSide;

    let obj = match shape.shape_type() {
        pptx::ShapeType::Rectangle => {
            let mut obj = SlideObject::shape(
                ShapeType::Rectangle,
                shape.x() as f64,
                shape.y() as f64,
                shape.width() as f64,
                shape.height() as f64,
            );
            obj.rotation = shape.rotation() as f64;
            obj.z_order = shape.z_order() as i32;
            obj
        }
        pptx::ShapeType::Ellipse => {
            let mut obj = SlideObject::shape(
                ShapeType::Ellipse,
                shape.x() as f64,
                shape.y() as f64,
                shape.width() as f64,
                shape.height() as f64,
            );
            obj.rotation = shape.rotation() as f64;
            obj.z_order = shape.z_order() as i32;
            obj
        }
        pptx::ShapeType::TextBox => {
            let mut obj = SlideObject::text_box(
                shape.x() as f64,
                shape.y() as f64,
                shape.width() as f64,
                shape.height() as f64,
            );
            obj.text = shape.text().unwrap_or_default();
            obj.text_alignment = TextAlignment::Left;
            obj.rotation = shape.rotation() as f64;
            obj.z_order = shape.z_order() as i32;
            obj
        }
        pptx::ShapeType::Picture => {
            let mut obj = SlideObject::image(
                shape.x() as f64,
                shape.y() as f64,
                shape.width() as f64,
                shape.height() as f64,
                shape.image_path().unwrap_or_default(),
            );
            obj.rotation = shape.rotation() as f64;
            obj.z_order = shape.z_order() as i32;
            obj
        }
        pptx::ShapeType::Table => {
            let mut obj = SlideObject::table(
                shape.x() as f64,
                shape.y() as f64,
                shape.width() as f64,
                shape.height() as f64,
                shape.table_rows().unwrap_or(1) as usize,
                shape.table_cols().unwrap_or(1) as usize,
            );
            // Import cell data
            if let Some(cells) = shape.table_cells() {
                for (row_idx, row) in cells.iter().enumerate() {
                    for (col_idx, cell_text) in row.iter().enumerate() {
                        if row_idx < obj.table_cells.len() && col_idx < obj.table_cells[row_idx].len() {
                            obj.table_cells[row_idx][col_idx].text = cell_text.clone();
                        }
                    }
                }
            }
            obj.rotation = shape.rotation() as f64;
            obj.z_order = shape.z_order() as i32;
            obj
        }
        pptx::ShapeType::Connector => {
            let mut obj = SlideObject::connector(
                ConnectorStyle::Straight,
                ConnectorPoint { x: shape.start_x() as f64, y: shape.start_y() as f64 },
                ConnectorPoint { x: shape.end_x() as f64, y: shape.end_y() as f64 },
                None, // start attachment
                None, // end attachment
            );
            obj.rotation = shape.rotation() as f64;
            obj.z_order = shape.z_order() as i32;
            obj
        }
        _ => return Ok(None),
    };

    // Import fill color
    if let Some(fill) = shape.fill() {
        if let Some(color) = fill.solid_color() {
            obj.style.fill_color = Some(format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2));
        }
    }

    // Import line color
    if let Some(line) = shape.line() {
        if let Some(color) = line.color() {
            obj.style.stroke_color = Some(format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2));
        }
        obj.style.stroke_width = line.width() as f64;
    }

    Ok(Some(obj))
}

#[cfg(feature = "pptx")]
fn import_background(bg: pptx::Background) -> Result<SlideBackground> {
    use crate::modules::impress::model::SlideBackground;

    if let Some(color) = bg.solid_color() {
        Ok(SlideBackground::Solid(format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2)))
    } else if let Some(gradient) = bg.gradient() {
        // Simplified gradient import
        let stops: Vec<(f64, String)> = gradient.stops()
            .map(|s| (s.position(), format!("#{:02X}{:02X}{:02X}", s.color().0, s.color().1, s.color().2)))
            .collect();
        Ok(SlideBackground::Gradient { stops, angle: gradient.angle() as f64 })
    } else if let Some(pattern) = bg.pattern() {
        Ok(SlideBackground::Pattern {
            fg_color: format!("#{:02X}{:02X}{:02X}", pattern.fg_color().0, pattern.fg_color().1, pattern.fg_color().2),
            bg_color: format!("#{:02X}{:02X}{:02X}", pattern.bg_color().0, pattern.bg_color().1, pattern.bg_color().2),
            pattern_type: pattern.pattern_type().to_string(),
        })
    } else {
        Ok(SlideBackground::Solid("#FFFFFF".to_string()))
    }
}

#[cfg(feature = "pptx")]
fn import_transition(pptx_transition: pptx::Transition) -> SlideTransition {
    use crate::modules::impress::model::{SlideTransition, TransitionType};

    let transition_type = match pptx_transition.transition_type() {
        pptx::TransitionType::None => TransitionType::None,
        pptx::TransitionType::Fade => TransitionType::Fade,
        pptx::TransitionType::Push => TransitionType::Push,
        pptx::TransitionType::Wipe => TransitionType::Wipe,
        pptx::TransitionType::Split => TransitionType::Split,
        pptx::TransitionType::Random => TransitionType::Random,
        _ => TransitionType::None,
    };

    SlideTransition {
        transition_type,
        duration: pptx_transition.duration() as f64,
        direction: None,
        sound: None,
        advance_on_click: pptx_transition.advance_on_click(),
        advance_after_time: pptx_transition.advance_after_time(),
    }
}

#[cfg(feature = "pptx")]
fn import_master_slide(master: pptx::SlideMaster, index: usize) -> Result<Slide> {
    let mut slide = Slide::new(
        format!("Master {}", index + 1),
        SlideLayout::TitleAndContent,
    );

    for shape in master.shapes() {
        if let Some(obj) = import_shape(shape)? {
            slide.add_object(obj);
        }
    }

    if let Some(bg) = master.background() {
        slide.background = import_background(bg)?;
    }

    Ok(slide)
}

#[cfg(feature = "pptx")]
/// Export ImpressModel to PPTX file
pub fn export_pptx(model: &ImpressModel, path: &Path) -> Result<()> {
    let mut document = PptxDocument::new();

    // Set slide size
    let (width, height) = model.slide_size();
    document.set_slide_size(width as u32, height as u32);

    // Export slides
    for slide in model.slides() {
        let pptx_slide = export_slide(slide)?;
        document.add_slide(pptx_slide);
    }

    // Export master slides
    for master in model.master_slides() {
        let pptx_master = export_master_slide(master)?;
        document.add_slide_master(pptx_master);
    }

    document.save(path)?;
    Ok(())
}

#[cfg(feature = "pptx")]
fn export_slide(slide: &Slide) -> Result<PptxSlide> {
    let mut pptx_slide = PptxSlide::new();

    // Export background
    if let Some(bg) = export_background(&slide.background)? {
        pptx_slide.set_background(bg);
    }

    // Export objects
    for obj in slide.objects() {
        if let Some(shape) = export_shape(obj)? {
            pptx_slide.add_shape(shape);
        }
    }

    // Export transition
    if let Some(transition) = export_transition(&slide.transition)? {
        pptx_slide.set_transition(transition);
    }

    Ok(pptx_slide)
}

#[cfg(feature = "pptx")]
fn export_shape(obj: &SlideObject) -> Result<Option<PptxShape>> {
    use crate::modules::impress::model::{ShapeType, SlideObject};

    let mut shape = match obj.object_type {
        ShapeType::Rectangle | ShapeType::RoundedRect => PptxShape::rectangle(
            obj.x as f32,
            obj.y as f32,
            obj.width as f32,
            obj.height as f32,
        ),
        ShapeType::Ellipse => PptxShape::ellipse(
            obj.x as f32,
            obj.y as f32,
            obj.width as f32,
            obj.height as f32,
        ),
        ShapeType::TextBox => {
            let mut shape = PptxShape::textbox(
                obj.x as f32,
                obj.y as f32,
                obj.width as f32,
                obj.height as f32,
            );
            shape.set_text(&obj.text);
            shape
        }
        ShapeType::Image => {
            let mut shape = PptxShape::picture(
                obj.x as f32,
                obj.y as f32,
                obj.width as f32,
                obj.height as f32,
                &obj.image_path,
            );
            shape
        }
        ShapeType::Table => {
            let mut shape = PptxShape::table(
                obj.x as f32,
                obj.y as f32,
                obj.width as f32,
                obj.height as f32,
                obj.table_cells.len() as u32,
                obj.table_cells[0].len() as u32,
            );
            // Export cell data
            for (row_idx, row) in obj.table_cells.iter().enumerate() {
                for (col_idx, cell) in row.iter().enumerate() {
                    shape.set_table_cell(row_idx as u32, col_idx as u32, &cell.text);
                }
            }
            shape
        }
        ShapeType::Connector => {
            if let (Some(start), Some(end)) = (&obj.connector_start, &obj.connector_end) {
                PptxShape::connector(
                    start.x as f32,
                    start.y as f32,
                    end.x as f32,
                    end.y as f32,
                )
            } else {
                return Ok(None);
            }
        }
        _ => return Ok(None),
    };

    // Apply rotation
    shape.set_rotation(obj.rotation as f32);
    shape.set_z_order(obj.z_order as u32);

    // Apply style
    if let Some(fill) = &obj.style.fill_color {
        if let Ok(color) = parse_color(fill) {
            shape.set_fill_color(color);
        }
    }

    if let Some(stroke) = &obj.style.stroke_color {
        if let Ok(color) = parse_color(stroke) {
            shape.set_line_color(color);
            shape.set_line_width(obj.style.stroke_width as f32);
        }
    }

    Ok(Some(shape))
}

#[cfg(feature = "pptx")]
fn export_background(bg: &SlideBackground) -> Result<Option<pptx::Background>> {
    use crate::modules::impress::model::SlideBackground;

    match bg {
        SlideBackground::Solid(color) => {
            if let Ok(c) = parse_color(color) {
                Ok(Some(pptx::Background::solid(c)))
            } else {
                Ok(None)
            }
        }
        SlideBackground::Gradient { stops, angle } => {
            let mut gradient = pptx::Gradient::new(*angle as f32);
            for (pos, color) in stops {
                if let Ok(c) = parse_color(color) {
                    gradient.add_stop(*pos as f32, c);
                }
            }
            Ok(Some(pptx::Background::gradient(gradient)))
        }
        SlideBackground::Pattern { fg_color, bg_color, pattern_type } => {
            if let (Ok(fg), Ok(bg)) = (parse_color(fg_color), parse_color(bg_color)) {
                Ok(Some(pptx::Background::pattern(fg, bg, pattern_type)))
            } else {
                Ok(None)
            }
        }
    }
}

#[cfg(feature = "pptx")]
fn export_transition(transition: &SlideTransition) -> Result<Option<pptx::Transition>> {
    use crate::modules::impress::model::{SlideTransition, TransitionType};

    let transition_type = match transition.transition_type {
        TransitionType::None => pptx::TransitionType::None,
        TransitionType::Fade => pptx::TransitionType::Fade,
        TransitionType::Push => pptx::TransitionType::Push,
        TransitionType::Wipe => pptx::TransitionType::Wipe,
        TransitionType::Split => pptx::TransitionType::Split,
        TransitionType::Random => pptx::TransitionType::Random,
        _ => pptx::TransitionType::None,
    };

    let mut pptx_transition = pptx::Transition::new(transition_type);
    pptx_transition.set_duration(transition.duration as f32);
    pptx_transition.set_advance_on_click(transition.advance_on_click);
    pptx_transition.set_advance_after_time(transition.advance_after_time);

    Ok(Some(pptx_transition))
}

#[cfg(feature = "pptx")]
fn export_master_slide(slide: &Slide) -> Result<pptx::SlideMaster> {
    let mut master = pptx::SlideMaster::new();

    if let Some(bg) = export_background(&slide.background)? {
        master.set_background(bg);
    }

    for obj in slide.objects() {
        if let Some(shape) = export_shape(obj)? {
            master.add_shape(shape);
        }
    }

    Ok(master)
}

#[cfg(feature = "pptx")]
fn parse_color(color_str: &str) -> Result<pptx::Color> {
    let color_str = color_str.trim_start_matches('#');
    let r = u8::from_str_radix(&color_str[0..2], 16)?;
    let g = u8::from_str_radix(&color_str[2..4], 16)?;
    let b = u8::from_str_radix(&color_str[4..6], 16)?;
    Ok(pptx::Color(r, g, b))
}

#[cfg(not(feature = "pptx"))]
pub fn import_pptx(_path: &std::path::Path) -> anyhow::Result<crate::modules::impress::model::ImpressModel> {
    Err(anyhow::anyhow!("PPTX support not compiled. Enable with --features pptx"))
}

#[cfg(not(feature = "pptx"))]
pub fn export_pptx(_model: &crate::modules::impress::model::ImpressModel, _path: &std::path::Path) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("PPTX support not compiled. Enable with --features pptx"))
}