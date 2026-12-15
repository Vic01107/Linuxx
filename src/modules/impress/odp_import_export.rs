#[cfg(feature = "odp")]
use crate::modules::impress::model::{
    ImpressModel, Slide, SlideObject, SlideLayout, SlideBackground, ShapeType,
    TextAlignment, SlideSizePreset, ConnectorStyle, SlideTransition, TransitionType,
    PlaceholderType, ConnectorPoint, AttachmentSide, TableCell,
};
#[cfg(feature = "odp")]
use zip::ZipArchive;
#[cfg(feature = "odp")]
use std::io::{Read, Write, BufReader, BufWriter};
#[cfg(feature = "odp")]
use std::path::Path;
#[cfg(feature = "odp")]
use std::sync::Arc;
#[cfg(feature = "odp")]
use quick_xml::events::Event;
#[cfg(feature = "odp")]
use quick_xml::Reader;
#[cfg(feature = "odp")]
use anyhow::Result;

#[cfg(feature = "odp")]
/// Import ODP file into ImpressModel
pub fn import_odp(path: &Path) -> Result<ImpressModel> {
    let file = std::fs::File::open(path)?;
    let mut archive = ZipArchive::new(file)?;

    let mut model = ImpressModel::new();

    // Read content.xml
    let mut content_xml = String::new();
    archive.by_name("content.xml")?.read_to_string(&mut content_xml)?;

    // Read styles.xml
    let mut styles_xml = String::new();
    if let Ok(mut f) = archive.by_name("styles.xml") {
        f.read_to_string(&mut styles_xml)?;
    }

    // Read meta.xml
    let mut meta_xml = String::new();
    if let Ok(mut f) = archive.by_name("meta.xml") {
        f.read_to_string(&mut meta_xml)?;
    }

    // Parse content
    parse_odp_content(&content_xml, &model)?;

    *model.title.write() = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();
    *model.path.write() = Some(path.to_path_buf());
    *model.modified.write() = false;

    Ok(model)
}

#[cfg(feature = "odp")]
fn parse_odp_content(content: &str, model: &Arc<ImpressModel>) -> Result<()> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(true);

    let mut in_slide = false;
    let mut current_slide: Option<Slide> = None;
    let mut in_shape = false;
    let mut current_shape_type: Option<ShapeType> = None;
    let mut shape_x = 0.0;
    let mut shape_y = 0.0;
    let mut shape_w = 0.0;
    let mut shape_h = 0.0;

    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                match e.name().as_ref() {
                    b"draw:page" => {
                        in_slide = true;
                        let mut slide = Slide::new(
                            "Slide".to_string(),
                            SlideLayout::Blank,
                        );
                        // Parse attributes
                        for attr in e.attributes() {
                            let attr = attr?;
                            if attr.key.as_ref() == b"draw:name" {
                                slide.name = String::from_utf8_lossy(&attr.value).to_string();
                            } else if attr.key.as_ref() == b"draw:style-name" {
                                // Could apply style
                            }
                        }
                        current_slide = Some(slide);
                    }
                    b"draw:frame" | b"draw:rect" | b"draw:ellipse" | b"draw:connector" => {
                        if !in_slide { continue; }
                        in_shape = true;

                        // Determine shape type
                        current_shape_type = match e.name().as_ref() {
                            b"draw:frame" => Some(ShapeType::TextBox),
                            b"draw:rect" => Some(ShapeType::Rectangle),
                            b"draw:ellipse" => Some(ShapeType::Ellipse),
                            b"draw:connector" => Some(ShapeType::Connector),
                            _ => None,
                        };

                        // Parse position and size
                        for attr in e.attributes() {
                            let attr = attr?;
                            let key = attr.key.as_ref();
                            let value = String::from_utf8_lossy(&attr.value);
                            match key {
                                b"svg:x" => shape_x = parse_length(&value),
                                b"svg:y" => shape_y = parse_length(&value),
                                b"svg:width" => shape_w = parse_length(&value),
                                b"svg:height" => shape_h = parse_length(&value),
                                _ => {}
                            }
                        }
                    }
                    b"draw:image" => {
                        if !in_slide { continue; }
                        in_shape = true;
                        current_shape_type = Some(ShapeType::Image);
                        let mut image_path = String::new();
                        for attr in e.attributes() {
                            let attr = attr?;
                            if attr.key.as_ref() == b"xlink:href" {
                                image_path = String::from_utf8_lossy(&attr.value).to_string();
                            } else if attr.key.as_ref() == b"svg:x" {
                                shape_x = parse_length(&String::from_utf8_lossy(&attr.value));
                            } else if attr.key.as_ref() == b"svg:y" {
                                shape_y = parse_length(&String::from_utf8_lossy(&attr.value));
                            } else if attr.key.as_ref() == b"svg:width" {
                                shape_w = parse_length(&String::from_utf8_lossy(&attr.value));
                            } else if attr.key.as_ref() == b"svg:height" {
                                shape_h = parse_length(&String::from_utf8_lossy(&attr.value));
                            }
                        }
                        if let Some(ref mut slide) = current_slide {
                            let obj = SlideObject::image(shape_x, shape_y, shape_w, shape_h, image_path);
                            slide.add_object(obj);
                        }
                        in_shape = false;
                    }
                    b"table:table" => {
                        if !in_slide { continue; }
                        in_shape = true;
                        current_shape_type = Some(ShapeType::Table);
                        let mut rows = 0;
                        let mut cols = 0;
                        for attr in e.attributes() {
                            let attr = attr?;
                            if attr.key.as_ref() == b"table:number-rows-repeated" {
                                rows = String::from_utf8_lossy(&attr.value).parse().unwrap_or(1);
                            } else if attr.key.as_ref() == b"table:number-columns-repeated" {
                                cols = String::from_utf8_lossy(&attr.value).parse().unwrap_or(1);
                            }
                        }
                        // Table parsing would be more complex - simplified here
                        if let Some(ref mut slide) = current_slide {
                            let obj = SlideObject::table(shape_x, shape_y, shape_w, shape_h, rows, cols);
                            slide.add_object(obj);
                        }
                    }
                    b"text:p" => {
                        // Text content inside shapes
                        if in_shape && current_shape_type == Some(ShapeType::TextBox) {
                            // Would parse text content
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                match e.name().as_ref() {
                    b"draw:page" => {
                        if let Some(slide) = current_slide.take() {
                            model.add_slide(slide);
                        }
                        in_slide = false;
                    }
                    b"draw:frame" | b"draw:rect" | b"draw:ellipse" | b"draw:connector" => {
                        if in_shape && in_slide {
                            if let (Some(ref mut slide), Some(shape_type)) = (&mut current_slide, current_shape_type) {
                                let obj = match shape_type {
                                    ShapeType::TextBox => SlideObject::text_box(shape_x, shape_y, shape_w, shape_h, String::new()),
                                    ShapeType::Rectangle => SlideObject::shape(shape_type, shape_x, shape_y, shape_w, shape_h),
                                    ShapeType::Ellipse => SlideObject::shape(shape_type, shape_x, shape_y, shape_w, shape_h),
                                    ShapeType::Connector => SlideObject::connector(
                                        ConnectorStyle::Straight,
                                        ConnectorPoint { x: shape_x, y: shape_y },
                                        ConnectorPoint { x: shape_x + shape_w, y: shape_y + shape_h },
                                        None, None
                                    ),
                                    _ => SlideObject::shape(shape_type, shape_x, shape_y, shape_w, shape_h),
                                };
                                slide.add_object(obj);
                            }
                        }
                        in_shape = false;
                        current_shape_type = None;
                    }
                    _ => {}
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

#[cfg(feature = "odp")]
fn parse_length(s: &str) -> f64 {
    // Parse lengths like "10cm", "100mm", "1in", "72pt"
    if s.ends_with("cm") {
        s.trim_end_matches("cm").parse::<f64>().unwrap_or(0.0) * 28.3465 // cm to points
    } else if s.ends_with("mm") {
        s.trim_end_matches("mm").parse::<f64>().unwrap_or(0.0) * 2.83465
    } else if s.ends_with("in") {
        s.trim_end_matches("in").parse::<f64>().unwrap_or(0.0) * 72.0
    } else if s.ends_with("pt") {
        s.trim_end_matches("pt").parse::<f64>().unwrap_or(0.0)
    } else {
        s.parse::<f64>().unwrap_or(0.0)
    }
}

#[cfg(feature = "odp")]
/// Export ImpressModel to ODP file
pub fn export_odp(model: &ImpressModel, path: &Path) -> Result<()> {
    let file = std::fs::File::create(path)?;
    let mut zip = zip::ZipWriter::new(BufWriter::new(file));

    // Create directory structure
    zip.add_directory("META-INF/", zip::write::FileOptions::default())?;
    zip.add_directory("Thumbnails/", zip::write::FileOptions::default())?;

    // Write mimetype (must be first, uncompressed)
    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", options)?;
    zip.write_all(b"application/vnd.oasis.opendocument.presentation")?;

    // Write manifest.xml
    write_manifest(&mut zip)?;

    // Write meta.xml
    write_meta_xml(&mut zip, model)?;

    // Write settings.xml
    write_settings_xml(&mut zip)?;

    // Write styles.xml
    write_styles_xml(&mut zip)?;

    // Write content.xml
    write_content_xml(&mut zip, model)?;

    zip.finish()?;
    Ok(())
}

#[cfg(feature = "odp")]
fn write_manifest(zip: &mut zip::ZipWriter<BufWriter<std::fs::File>>) -> Result<()> {
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">
  <manifest:file-entry manifest:media-type="application/vnd.oasis.opendocument.presentation" manifest:full-path="/"/>
  <manifest:file-entry manifest:media-type="text/xml" manifest:full-path="content.xml"/>
  <manifest:file-entry manifest:media-type="text/xml" manifest:full-path="styles.xml"/>
  <manifest:file-entry manifest:media-type="text/xml" manifest:full-path="meta.xml"/>
  <manifest:file-entry manifest:media-type="text/xml" manifest:full-path="settings.xml"/>
</manifest:manifest>"#;

    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("META-INF/manifest.xml", options)?;
    zip.write_all(manifest.as_bytes())?;
    Ok(())
}

#[cfg(feature = "odp")]
fn write_meta_xml(zip: &mut zip::ZipWriter<BufWriter<std::fs::File>>, model: &Arc<ImpressModel>) -> Result<()> {
    let title = model.title();
    let meta = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                      xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"
                      xmlns:dc="http://purl.org/dc/elements/1.1/"
                      xmlns:xlink="http://www.w3.org/1999/xlink">
  <office:meta>
    <meta:generator>Linux Office Suite</meta:generator>
    <dc:title>{}</dc:title>
    <dc:creator>Linux Office Suite</dc:creator>
    <meta:creation-date>{}</meta:creation-date>
    <meta:editing-cycles>1</meta:editing-cycles>
  </office:meta>
</office:document-meta>"#, title, chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S"));

    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("meta.xml", options)?;
    zip.write_all(meta.as_bytes())?;
    Ok(())
}

#[cfg(feature = "odp")]
fn write_settings_xml(zip: &mut zip::ZipWriter<BufWriter<std::fs::File>>) -> Result<()> {
    let settings = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-settings xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                          xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0">
  <office:settings/>
</office:document-settings>"#;

    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("settings.xml", options)?;
    zip.write_all(settings.as_bytes())?;
    Ok(())
}

#[cfg(feature = "odp")]
fn write_styles_xml(zip: &mut zip::ZipWriter<BufWriter<std::fs::File>>) -> Result<()> {
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                        xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
                        xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
                        xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
                        xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:draw:1.0"
                        xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
                        xmlns:xlink="http://www.w3.org/1999/xlink"
                        xmlns:dc="http://purl.org/dc/elements/1.1/"
                        xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"
                        xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"
                        xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"
                        xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
                        xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"
                        xmlns:dr3d="urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0"
                        xmlns:math="http://www.w3.org/1998/Math/MathML"
                        xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0"
                        xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0"
                        xmlns:ooo="http://openoffice.org/2004/office"
                        xmlns:ooow="http://openoffice.org/2004/writer"
                        xmlns:oooc="http://openoffice.org/2004/calc"
                        xmlns:dom="http://www.w3.org/2001/xml-events"
                        xmlns:xforms="http://www.w3.org/2002/xforms"
                        xmlns:xsd="http://www.w3.org/2001/XMLSchema"
                        xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
                        xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil:1.0"
                        xmlns:animation="urn:oasis:names:tc:opendocument:xmlns:animation:1.0"
                        xmlns:officeooo="http://openoffice.org/2009/office"
                        xmlns:tableooo="http://openoffice.org/2009/table"
                        xmlns:drawooo="http://openoffice.org/2010/draw">
  <office:styles/>
  <office:automatic-styles/>
</office:document-styles>"#;

    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("styles.xml", options)?;
    zip.write_all(styles.as_bytes())?;
    Ok(())
}

#[cfg(feature = "odp")]
fn write_content_xml(zip: &mut zip::ZipWriter<BufWriter<std::fs::File>>, model: &Arc<ImpressModel>) -> Result<()> {
    let mut content = String::new();
    content.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                         xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
                         xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
                         xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
                         xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:draw:1.0"
                         xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
                         xmlns:xlink="http://www.w3.org/1999/xlink"
                         xmlns:dc="http://purl.org/dc/elements/1.1/"
                         xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"
                         xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"
                         xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"
                         xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
                         xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"
                         xmlns:dr3d="urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0"
                         xmlns:math="http://www.w3.org/1998/Math/MathML"
                         xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0"
                         xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0"
                         xmlns:ooo="http://openoffice.org/2004/office"
                         xmlns:ooow="http://openoffice.org/2004/writer"
                         xmlns:oooc="http://openoffice.org/2004/calc"
                         xmlns:dom="http://www.w3.org/2001/xml-events"
                         xmlns:xforms="http://www.w3.org/2002/xforms"
                         xmlns:xsd="http://www.w3.org/2001/XMLSchema"
                         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
                         xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil:1.0"
                         xmlns:animation="urn:oasis:names:tc:opendocument:xmlns:animation:1.0"
                         xmlns:officeooo="http://openoffice.org/2009/office"
                         xmlns:tableooo="http://openoffice.org/2009/table"
                         xmlns:drawooo="http://openoffice.org/2010/draw">
  <office:automatic-styles/>
  <office:body>
    <office:presentation>"#);

    // Write slides
    for (index, slide) in model.slides().iter().enumerate() {
        content.push_str(&format!(
            r#"      <draw:page draw:name="Slide {}" draw:style-name="dp{}">"#,
            index + 1, index + 1
        ));
        content.push_str("\n");

        // Write slide background
        let bg_style = export_background_odp(&slide.background);
        content.push_str(&bg_style);
        content.push_str("\n");

        // Write objects
        for obj in slide.objects_in_z_order() {
            content.push_str(&export_object_odp(obj));
            content.push_str("\n");
        }

        content.push_str(r#"      </draw:page>"#);
        content.push_str("\n");
    }

    content.push_str(r#"    </office:presentation>
  </office:body>
</office:document-content>"#);

    let options = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("content.xml", options)?;
    zip.write_all(content.as_bytes())?;
    Ok(())
}

#[cfg(feature = "odp")]
fn export_background_odp(bg: &SlideBackground) -> String {
    use crate::modules::impress::model::SlideBackground;

    match bg {
        SlideBackground::Solid(color) => {
            format!(r#"        <draw:fill-color draw:color="{}"/>"#, color)
        }
        SlideBackground::Gradient { stops, angle } => {
            // Simplified gradient
            let first_color = stops.first().map(|(_, c)| c).unwrap_or("#FFFFFF");
            format!(r#"        <draw:gradient draw:name="bg_grad" draw:angle="{}" draw:start-color="{}"/>"#, angle, first_color)
        }
        SlideBackground::Pattern { fg_color, bg_color, pattern_type } => {
            format!(r#"        <draw:hatch draw:name="bg_hatch" draw:color="{}" draw:background-color="{}"/>"#, fg_color, bg_color)
        }
    }
}

#[cfg(feature = "odp")]
fn export_object_odp(obj: &SlideObject) -> String {
    use crate::modules::impress::model::{SlideObject, ShapeType, ConnectorStyle};

    match obj {
        SlideObject::TextBox { x, y, width, height, content, font_size, color, alignment, bold, italic, font_family, .. } => {
            let color_str = color.trim_start_matches('#');
            format!(
                r#"        <draw:frame draw:name="textbox{}" draw:style-name="fr{}" svg:x="{:.2}pt" svg:y="{:.2}pt" svg:width="{:.2}pt" svg:height="{:.2}pt">
          <draw:text-box/>
          <text:p text:style-name="P1">{}</text:p>
        </draw:frame>"#,
                obj.id, obj.id, x, y, width, height,
                escape_xml(content)
            )
        }
        SlideObject::Shape { x, y, width, height, shape_type, fill_color, stroke_color, stroke_width, rotation } => {
            let shape_tag = match shape_type {
                ShapeType::Rectangle => "draw:rect",
                ShapeType::Ellipse => "draw:ellipse",
                ShapeType::Line => "draw:line",
                ShapeType::Arrow => "draw:connector",
                _ => "draw:rect",
            };
            let fill = fill_color.as_ref().map(|c| format!(r#" draw:fill-color="{}""#, c)).unwrap_or_default();
            let stroke = stroke_color.as_ref().map(|c| format!(r#" draw:stroke-color="{}""#, c)).unwrap_or_default();
            format!(
                r#"        <{} draw:name="shape{}" svg:x="{:.2}pt" svg:y="{:.2}pt" svg:width="{:.2}pt" svg:height="{:.2}pt"{}{}/>"#,
                shape_tag, obj.id, x, y, width, height, fill, stroke
            )
        }
        SlideObject::Image { x, y, width, height, path } => {
            format!(
                r#"        <draw:frame draw:name="image{}" svg:x="{:.2}pt" svg:y="{:.2}pt" svg:width="{:.2}pt" svg:height="{:.2}pt">
          <draw:image xlink:href="{}"/>
        </draw:frame>"#,
                obj.id, x, y, width, height, escape_xml(path)
            )
        }
        SlideObject::Table { x, y, width, height, rows, cols, .. } => {
            format!(
                r#"        <table:table table:name="table{}" table:style-name="ta1" svg:x="{:.2}pt" svg:y="{:.2}pt" svg:width="{:.2}pt" svg:height="{:.2}pt">
          <table:table-column table:number-columns-repeated="{}"/>
          <table:table-row table:number-rows-repeated="{}"/>
        </table:table>"#,
                obj.id, x, y, width, height, cols, rows
            )
        }
        SlideObject::Connector { start, end, stroke_color, stroke_width, style } => {
            let connector_type = match style {
                ConnectorStyle::Straight => "standard",
                ConnectorStyle::Elbow => "lines",
                ConnectorStyle::Curved => "curved",
            };
            let stroke = stroke_color.as_ref().map(|c| format!(r#" draw:stroke-color="{}""#, c)).unwrap_or_default();
            format!(
                r#"        <draw:connector draw:name="conn{}" draw:type="{}" svg:x1="{:.2}pt" svg:y1="{:.2}pt" svg:x2="{:.2}pt" svg:y2="{:.2}pt"{}/>"#,
                obj.id, connector_type, start.x, start.y, end.x, end.y, stroke
            )
        }
    }
}

#[cfg(feature = "odp")]
fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
     .replace('<', "&lt;")
     .replace('>', "&gt;")
     .replace('"', "&quot;")
     .replace('\'', "&apos;")
}

#[cfg(not(feature = "odp"))]
pub fn import_odp(_path: &std::path::Path) -> anyhow::Result<crate::modules::impress::model::ImpressModel> {
    Err(anyhow::anyhow!("ODP support not compiled. Enable with --features odp"))
}

#[cfg(not(feature = "odp"))]
pub fn export_odp(_model: &crate::modules::impress::model::ImpressModel, _path: &std::path::Path) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("ODP support not compiled. Enable with --features odp"))
}