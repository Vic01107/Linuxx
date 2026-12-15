#[cfg(feature = "docx")]
use crate::modules::writer::model::WriterModel;
#[cfg(feature = "docx")]
use docx_rs::*;
#[cfg(feature = "docx")]
use std::path::Path;
#[cfg(feature = "docx")]
use anyhow::Result;
#[cfg(feature = "docx")]
use std::fs::File;
#[cfg(feature = "docx")]
use std::io::Read;

#[cfg(feature = "docx")]
/// Import DOCX file into WriterModel
pub fn import_docx(path: &Path) -> Result<WriterModel> {
    let mut file = File::open(path)?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)?;

    let docx = read_docx(&buffer)?;
    let model = WriterModel::new();

    // Parse document body
    if let Some(body) = docx.document.body {
        parse_body(body, &model)?;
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

#[cfg(feature = "docx")]
fn parse_body(body: Body, model: &WriterModel) -> Result<()> {
    for child in body.children {
        match child {
            BodyChild::Paragraph(p) => {
                parse_paragraph(p, model)?;
            }
            BodyChild::Table(t) => {
                parse_table(t, model)?;
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(feature = "docx")]
fn parse_paragraph(paragraph: Paragraph, model: &Arc<WriterModel>) -> Result<()> {
    let mut text = String::new();
    let mut runs_info = Vec::new();

    for run in paragraph.runs {
        let mut run_text = String::new();
        let mut bold = false;
        let mut italic = false;
        let mut underline = false;
        let mut font_size: Option<f64> = None;
        let mut font_family: Option<String> = None;
        let mut color: Option<String> = None;

        for child in run.children {
            match child {
                RunChild::Text(t) => {
                    run_text.push_str(&t.text);
                }
                RunChild::Break(_) => {
                    run_text.push('\n');
                }
                _ => {}
            }
        }

        // Parse run properties
        if let Some(props) = run.property {
            if let Some(b) = props.bold { bold = b.val.unwrap_or(false); }
            if let Some(i) = props.italic { italic = i.val.unwrap_or(false); }
            if let Some(u) = props.underline { underline = u.val != UnderlineType::None; }
            if let Some(sz) = props.size { font_size = Some(sz.val as f64 / 2.0); } // half-points to points
            if let Some(rfonts) = props.run_fonts { font_family = rfonts.ascii.or(rfonts.h_ansi); }
            if let Some(c) = props.color { color = Some(format!("#{}", c.val)); }
        }

        if !run_text.is_empty() {
            runs_info.push((run_text, bold, italic, underline, font_size, font_family, color));
        }
    }

    // Insert into buffer with formatting
    let end = model.buffer.end_iter();
    let mut iter = end;

    for (run_text, bold, italic, underline, font_size, font_family, color) in runs_info {
        let tag_name = build_tag_name(bold, italic, underline, font_size, font_family.as_deref(), color.as_deref());
        ensure_tag_exists(model, &tag_name, bold, italic, underline, font_size, font_family.as_deref(), color.as_deref())?;

        let tag = model.buffer.tag_table().lookup(&tag_name).unwrap();
        model.buffer.insert_with_tags(&mut iter, &run_text, &[&tag]);
    }

    // Add newline
    model.buffer.insert(&mut iter, "\n");

    Ok(())
}

#[cfg(feature = "docx")]
fn parse_table(table: Table, model: &Arc<WriterModel>) -> Result<()> {
    // Basic table support - convert to tab-separated text for now
    let end = model.buffer.end_iter();
    let mut iter = end;

    for row in table.rows {
        let mut row_text = String::new();
        for cell in row.cells {
            for paragraph in cell.paragraphs {
                for run in paragraph.runs {
                    for child in run.children {
                        if let RunChild::Text(t) = child {
                            row_text.push_str(&t.text);
                        }
                    }
                }
                row_text.push(' ');
            }
            row_text.push('\t');
        }
        row_text.push('\n');
        model.buffer.insert(&mut iter, &row_text);
    }
    model.buffer.insert(&mut iter, "\n");

    Ok(())
}

#[cfg(feature = "docx")]
fn build_tag_name(bold: bool, italic: bool, underline: bool, font_size: Option<f64>, font_family: Option<&str>, color: Option<&str>) -> String {
    let mut parts = Vec::new();
    if bold { parts.push("b"); }
    if italic { parts.push("i"); }
    if underline { parts.push("u"); }
    if let Some(sz) = font_size { parts.push(&format!("sz{}", sz)); }
    if let Some(ff) = font_family { parts.push(&format!("ff{}", ff.replace(' ', ""))); }
    if let Some(c) = color { parts.push(&format!("c{}", c.replace('#', ""))); }
    format!("docx_{}", parts.join("_"))
}

#[cfg(feature = "docx")]
fn ensure_tag_exists(model: &Arc<WriterModel>, tag_name: &str, bold: bool, italic: bool, underline: bool, font_size: Option<f64>, font_family: Option<&str>, color: Option<&str>) -> Result<()> {
    let tag_table = model.buffer.tag_table();
    if tag_table.lookup(tag_name).is_some() {
        return Ok(());
    }

    let tag = gtk4::TextTag::new(Some(tag_name));
    if bold { tag.set_property("weight", pango::Weight::Bold.to_value()); }
    if italic { tag.set_property("style", pango::Style::Italic.to_value()); }
    if underline { tag.set_property("underline", pango::Underline::Single.to_value()); }
    if let Some(sz) = font_size { tag.set_property("size", (sz * 1024.0) as i32); }
    if let Some(ff) = font_family { tag.set_property("family", ff); }
    if let Some(c) = color { tag.set_property("foreground", c); }

    tag_table.add(&tag).ok();
    Ok(())
}

#[cfg(feature = "docx")]
/// Export WriterModel to DOCX file
pub fn export_docx(model: &WriterModel, path: &Path) -> Result<()> {
    let mut doc = Docx::new();

    // Add default styles
    doc = add_default_styles(doc);

    // Convert buffer content to paragraphs
    let paragraphs = buffer_to_paragraphs(model)?;

    for para in paragraphs {
        doc = doc.add_paragraph(para);
    }

    // Save
    let file = File::create(path)?;
    doc.build().pack(file)?;

    Ok(())
}

#[cfg(feature = "docx")]
fn add_default_styles(doc: Docx) -> Docx {
    doc.add_style(
        Style::new("Normal", StyleType::Paragraph)
            .name("Normal")
            .run_property(RunFonts::new().ascii("Noto Serif"))
            .run_property(RunSize::new(24)) // 12pt = 24 half-points
    )
}

#[cfg(feature = "docx")]
fn buffer_to_paragraphs(model: &Arc<WriterModel>) -> Result<Vec<Paragraph>> {
    let mut paragraphs = Vec::new();
    let start = model.buffer.start_iter();
    let end = model.buffer.end_iter();

    let mut iter = start;
    while iter < end {
        let line_start = iter.clone();
        line_start.set_line_offset(0);
        let line_end = iter.clone();
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let text = model.buffer.text(&line_start, &line_end, false);

        // Get tags applied to this line
        let mut runs = Vec::new();
        let mut current_run = String::new();
        let mut current_bold = false;
        let mut current_italic = false;
        let mut current_underline = false;
        let mut current_font_size: Option<f64> = None;
        let mut current_font_family: Option<String> = None;
        let mut current_color: Option<String> = None;

        // Check tags at start of line
        let tag_table = model.buffer.tag_table();
        tag_table.foreach(|tag| {
            if line_start.has_tag(&tag) {
                let name = tag.name().unwrap_or_default();
                if name == "bold" { current_bold = true; }
                if name == "italic" { current_italic = true; }
                if name == "underline" { current_underline = true; }
                // Could extract more properties
            }
            glib::Continue(true)
        });

        let mut run = Run::new().add_text(Text::new(&text));
        if current_bold { run = run.bold(); }
        if current_italic { run = run.italic(); }
        if current_underline { run = run.underline(UnderlineType::Single); }

        paragraphs.push(Paragraph::new().add_run(run));

        if !iter.forward_line() { break; }
    }

    Ok(paragraphs)
}

#[cfg(not(feature = "docx"))]
pub fn import_docx(_path: &std::path::Path) -> anyhow::Result<crate::modules::writer::model::WriterModel> {
    Err(anyhow::anyhow!("DOCX support not compiled. Enable with --features docx"))
}

#[cfg(not(feature = "docx"))]
pub fn export_docx(_model: &crate::modules::writer::model::WriterModel, _path: &std::path::Path) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("DOCX support not compiled. Enable with --features docx"))
}
