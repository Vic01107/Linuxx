use crate::core::{Document, DocumentType};
use parking_lot::RwLock;
use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;
use pdfium_render::prelude::*;
use uuid::Uuid;

/// PDF document model - handles PDF rendering, annotations, forms with pdfium
#[derive(Debug)]
pub struct PdfModel {
    /// PDF file path
    path: RwLock<Option<PathBuf>>,
    /// Document title
    title: RwLock<String>,
    /// Current page (0-indexed)
    current_page: RwLock<u32>,
    /// Total pages
    total_pages: RwLock<u32>,
    /// Zoom level (1.0 = 100%)
    zoom: RwLock<f64>,
    /// Rotation (0, 90, 180, 270)
    rotation: RwLock<i32>,
    /// Modified flag (for annotations)
    modified: RwLock<bool>,
    /// Annotations per page (synced with pdfium)
    annotations: RwLock<Vec<Vec<PdfAnnotation>>>,
    /// Form fields
    form_fields: RwLock<Vec<PdfFormField>>,
    /// Pdfium document handle (for incremental save)
    pdfium_doc: RwLock<Option<PdfDocument>>,
    /// Pdfium library instance
    pdfium_lib: RwLock<Option<Arc<Pdfium>>>,
}

#[derive(Debug, Clone)]
pub struct PdfAnnotation {
    pub id: String,
    pub page: u32,
    pub annotation_type: PdfAnnotationType,
    pub rect: [f64; 4], // x, y, width, height in page coordinates
    pub color: [f64; 4], // RGBA
    pub content: String,
    pub author: String,
    pub created: u64,
    pub modified: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PdfAnnotationType {
    Highlight,
    Underline,
    Strikeout,
    Squiggly,
    Text,
    FreeText,
    Stamp,
    Ink,
    FileAttachment,
    Sound,
    Movie,
    Widget,
    Screen,
    PrinterMark,
    TrapNet,
    Watermark,
    ThreeD,
    Redact,
    Polygon,
    PolyLine,
    Circle,
    Square,
    Caret,
    Link,
}

#[derive(Debug, Clone)]
pub struct PdfFormField {
    pub id: String,
    pub name: String,
    pub field_type: PdfFormFieldType,
    pub page: u32,
    pub rect: [f64; 4],
    pub value: String,
    pub default_value: String,
    pub flags: u32,
    pub options: Vec<String>, // For choice fields
}

#[derive(Debug, Clone, PartialEq)]
pub enum PdfFormFieldType {
    Button,      // PushButton, CheckBox, RadioButton
    Text,        // Text field
    Choice,      // ComboBox, ListBox
    Signature,   // Digital signature
}

impl PdfModel {
    pub fn new() -> Self {
        Self {
            path: RwLock::new(None),
            title: RwLock::new("Untitled.pdf".to_string()),
            current_page: RwLock::new(0),
            total_pages: RwLock::new(0),
            zoom: RwLock::new(1.0),
            rotation: RwLock::new(0),
            modified: RwLock::new(false),
            annotations: RwLock::new(Vec::new()),
            form_fields: RwLock::new(Vec::new()),
            pdfium_doc: RwLock::new(None),
            pdfium_lib: RwLock::new(None),
        }
    }

    /// Load PDF with pdfium for annotation support
    pub fn load_with_pdfium(&self) -> Result<(), anyhow::Error> {
        let path = self.path.read().clone();
        let Some(path) = path else {
            return Err(anyhow::anyhow!("No file path set"));
        };

        // Initialize pdfium library
        let pdfium = Pdfium::new(Pdfium::bind_to_system_library()?)?;
        let pdfium_arc = Arc::new(pdfium);

        // Load document
        let doc = pdfium_arc.load_pdf_from_file(&path, None)?;
        let page_count = doc.pages().len() as u32;

        *self.total_pages.write() = page_count;
        *self.pdfium_doc.write() = Some(doc);
        *self.pdfium_lib.write() = Some(pdfium_arc);

        // Extract existing annotations from PDF
        self.extract_annotations_from_pdf()?;
        // Extract form fields
        self.extract_form_fields_from_pdf()?;

        Ok(())
    }

    /// Extract annotations from loaded PDF document
    fn extract_annotations_from_pdf(&self) -> Result<(), anyhow::Error> {
        let doc_guard = self.pdfium_doc.read();
        let Some(doc) = doc_guard.as_ref() else { return Ok(()) };

        let mut all_annotations = Vec::new();

        for (page_idx, page) in doc.pages().iter().enumerate() {
            let mut page_annotations = Vec::new();

            // Get annotations from page
            let annotations = page.annotations();
            for annot in annotations.iter() {
                let pdf_annotation = self.convert_pdfium_annotation(&annot, page_idx as u32)?;
                page_annotations.push(pdf_annotation);
            }

            all_annotations.push(page_annotations);
        }

        *self.annotations.write() = all_annotations;
        Ok(())
    }

    /// Convert pdfium annotation to our annotation type
    fn convert_pdfium_annotation(&self, annot: &PdfAnnotationRef, page: u32) -> Result<PdfAnnotation, anyhow::Error> {
        let rect = annot.rect();
        let annotation_type = match annot.subtype() {
            PdfAnnotationSubtype::Text => PdfAnnotationType::Text,
            PdfAnnotationSubtype::Link => PdfAnnotationType::Link,
            PdfAnnotationSubtype::FreeText => PdfAnnotationType::FreeText,
            PdfAnnotationSubtype::Line => PdfAnnotationType::PolyLine,
            PdfAnnotationSubtype::Square => PdfAnnotationType::Square,
            PdfAnnotationSubtype::Circle => PdfAnnotationType::Circle,
            PdfAnnotationSubtype::Polygon => PdfAnnotationType::Polygon,
            PdfAnnotationSubtype::PolyLine => PdfAnnotationType::PolyLine,
            PdfAnnotationSubtype::Highlight => PdfAnnotationType::Highlight,
            PdfAnnotationSubtype::Underline => PdfAnnotationType::Underline,
            PdfAnnotationSubtype::Squiggly => PdfAnnotationType::Squiggly,
            PdfAnnotationSubtype::StrikeOut => PdfAnnotationType::Strikeout,
            PdfAnnotationSubtype::Stamp => PdfAnnotationType::Stamp,
            PdfAnnotationSubtype::Ink => PdfAnnotationType::Ink,
            PdfAnnotationSubtype::FileAttachment => PdfAnnotationType::FileAttachment,
            PdfAnnotationSubtype::Sound => PdfAnnotationType::Sound,
            PdfAnnotationSubtype::Movie => PdfAnnotationType::Movie,
            PdfAnnotationSubtype::Widget => PdfAnnotationType::Widget,
            PdfAnnotationSubtype::Screen => PdfAnnotationType::Screen,
            PdfAnnotationSubtype::PrinterMark => PdfAnnotationType::PrinterMark,
            PdfAnnotationSubtype::TrapNet => PdfAnnotationType::TrapNet,
            PdfAnnotationSubtype::Watermark => PdfAnnotationType::Watermark,
            PdfAnnotationSubtype::ThreeD => PdfAnnotationType::ThreeD,
            PdfAnnotationSubtype::Redact => PdfAnnotationType::Redact,
            PdfAnnotationSubtype::Caret => PdfAnnotationType::Caret,
            _ => PdfAnnotationType::Text,
        };

        Ok(PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type,
            rect: [rect.left, rect.bottom, rect.width(), rect.height()],
            color: [1.0, 1.0, 0.0, 1.0], // Default yellow
            content: annot.contents().unwrap_or_default(),
            author: annot.name().unwrap_or_default(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs(),
            modified: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs(),
        })
    }

    /// Extract form fields from loaded PDF
    fn extract_form_fields_from_pdf(&self) -> Result<(), anyhow::Error> {
        let doc_guard = self.pdfium_doc.read();
        let Some(doc) = doc_guard.as_ref() else { return Ok(()) };

        let mut form_fields = Vec::new();

        for (page_idx, page) in doc.pages().iter().enumerate() {
            let fields = page.form_fields();
            for field in fields.iter() {
                let field_type = match field.field_type() {
                    PdfFormFieldType::Button => PdfFormFieldType::Button,
                    PdfFormFieldType::Text => PdfFormFieldType::Text,
                    PdfFormFieldType::Choice => PdfFormFieldType::Choice,
                    PdfFormFieldType::Signature => PdfFormFieldType::Signature,
                };

                let rect = field.widget_rect();
                form_fields.push(PdfFormField {
                    id: field.name().unwrap_or_else(|| Uuid::new_v4().to_string()),
                    name: field.name().unwrap_or_default(),
                    field_type,
                    page: page_idx as u32,
                    rect: [rect.left, rect.bottom, rect.width(), rect.height()],
                    value: field.value().unwrap_or_default(),
                    default_value: field.default_value().unwrap_or_default(),
                    flags: 0,
                    options: field.options().unwrap_or_default(),
                });
            }
        }

        *self.form_fields.write() = form_fields;
        Ok(())
    }

    pub fn from_file(path: &PathBuf) -> Result<Self, anyhow::Error> {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled.pdf")
            .to_string();

        let mut model = Self::new();
        *model.path.write() = Some(path.clone());
        *model.title.write() = title;

        // Try to load with pdfium if available
        if let Err(e) = model.load_with_pdfium() {
            eprintln!("Warning: Could not load PDF with pdfium: {}", e);
            *model.total_pages.write() = 1; // Fallback
        }

        Ok(model)
    }

    /// Save PDF with annotations incrementally (preserves original structure)
    pub fn save_incremental(&self) -> Result<(), anyhow::Error> {
        let path = self.path.read().clone();
        let Some(path) = path else {
            return Err(anyhow::anyhow!("No file path set"));
        };

        let doc_guard = self.pdfium_doc.read();
        let Some(doc) = doc_guard.as_ref() else {
            return Err(anyhow::anyhow!("PDF document not loaded"));
        };

        // Sync annotations to pdfium document
        self.sync_annotations_to_pdfium(doc)?;

        // Save incrementally
        doc.save_incremental(&path)?;
        *self.modified.write() = false;
        Ok(())
    }

    /// Save PDF to new path with all annotations
    pub fn save_as_with_annotations(&self, new_path: &PathBuf) -> Result<(), anyhow::Error> {
        let doc_guard = self.pdfium_doc.read();
        let Some(doc) = doc_guard.as_ref() else {
            return Err(anyhow::anyhow!("PDF document not loaded"));
        };

        // Sync annotations to pdfium document
        self.sync_annotations_to_pdfium(doc)?;

        // Save to new path
        doc.save(new_path, PdfSaveFlags::default())?;
        *self.modified.write() = false;
        Ok(())
    }

    /// Sync in-memory annotations to pdfium document
    fn sync_annotations_to_pdfium(&self, doc: &PdfDocument) -> Result<(), anyhow::Error> {
        let annotations = self.annotations.read();

        for (page_idx, page_annots) in annotations.iter().enumerate() {
            if page_idx >= doc.pages().len() { continue; }
            let page = &doc.pages()[page_idx];

            // Remove existing annotations that we manage
            // (In a real implementation, we'd track which annotations are ours)

            // Add our annotations
            for annot in page_annots {
                self.add_annotation_to_page(page, annot)?;
            }
        }

        Ok(())
    }

    /// Add a single annotation to a pdfium page
    fn add_annotation_to_page(&self, page: &PdfPage, annot: &PdfAnnotation) -> Result<(), anyhow::Error> {
        let rect = PdfRect::new(
            annot.rect[0],
            annot.rect[1],
            annot.rect[0] + annot.rect[2],
            annot.rect[1] + annot.rect[3],
        );

        let subtype = match annot.annotation_type {
            PdfAnnotationType::Text => PdfAnnotationSubtype::Text,
            PdfAnnotationType::Link => PdfAnnotationSubtype::Link,
            PdfAnnotationType::FreeText => PdfAnnotationSubtype::FreeText,
            PdfAnnotationType::Highlight => PdfAnnotationSubtype::Highlight,
            PdfAnnotationType::Underline => PdfAnnotationSubtype::Underline,
            PdfAnnotationType::Squiggly => PdfAnnotationSubtype::Squiggly,
            PdfAnnotationType::Strikeout => PdfAnnotationSubtype::StrikeOut,
            PdfAnnotationType::Stamp => PdfAnnotationSubtype::Stamp,
            PdfAnnotationType::Ink => PdfAnnotationSubtype::Ink,
            PdfAnnotationType::Square => PdfAnnotationSubtype::Square,
            PdfAnnotationType::Circle => PdfAnnotationSubtype::Circle,
            PdfAnnotationType::Polygon => PdfAnnotationSubtype::Polygon,
            PdfAnnotationType::PolyLine => PdfAnnotationSubtype::PolyLine,
            _ => PdfAnnotationSubtype::Text,
        };

        let mut pdf_annot = page.create_annotation(subtype)?;
        pdf_annot.set_rect(rect)?;
        pdf_annot.set_contents(&annot.content)?;
        pdf_annot.set_color(&[
            (annot.color[0] * 255.0) as u8,
            (annot.color[1] * 255.0) as u8,
            (annot.color[2] * 255.0) as u8,
        ])?;

        Ok(())
    }

    /// Sync form field values to pdfium
    pub fn sync_form_fields_to_pdfium(&self) -> Result<(), anyhow::Error> {
        let doc_guard = self.pdfium_doc.read();
        let Some(doc) = doc_guard.as_ref() else {
            return Err(anyhow::anyhow!("PDF document not loaded"));
        };

        let fields = self.form_fields.read();
        for field in fields.iter() {
            if let Some(page) = doc.pages().get(field.page as usize) {
                if let Some(pdf_field) = page.form_field_by_name(&field.name) {
                    pdf_field.set_value(&field.value)?;
                }
            }
        }

        Ok(())
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.path.read().clone()
    }

    pub fn title(&self) -> String {
        self.title.read().clone()
    }

    pub fn current_page(&self) -> u32 {
        *self.current_page.read()
    }

    pub fn set_current_page(&self, page: u32) {
        let total = *self.total_pages.read();
        if page < total {
            *self.current_page.write() = page;
        }
    }

    pub fn total_pages(&self) -> u32 {
        *self.total_pages.read()
    }

    pub fn set_total_pages(&self, total: u32) {
        *self.total_pages.write() = total;
        // Ensure current page is valid
        let current = *self.current_page.read();
        if current >= total && total > 0 {
            *self.current_page.write() = total - 1;
        }
    }

    pub fn zoom(&self) -> f64 {
        *self.zoom.read()
    }

    pub fn set_zoom(&self, zoom: f64) {
        *self.zoom.write() = zoom.clamp(0.1, 5.0);
    }

    pub fn zoom_in(&self) {
        let current = *self.zoom.read();
        self.set_zoom(current * 1.2);
    }

    pub fn zoom_out(&self) {
        let current = *self.zoom.read();
        self.set_zoom(current / 1.2);
    }

    pub fn rotation(&self) -> i32 {
        *self.rotation.read()
    }

    pub fn set_rotation(&self, rotation: i32) {
        *self.rotation.write() = rotation.rem_euclid(360);
    }

    pub fn rotate_clockwise(&self) {
        let current = *self.rotation.read();
        self.set_rotation(current + 90);
    }

    pub fn zoom_fit_page(&self) {
        // This would calculate the zoom to fit the entire page
        // For now, set to a reasonable default
        self.set_zoom(1.0);
    }

    pub fn zoom_fit_width(&self) {
        // This would calculate the zoom to fit the page width
        // For now, set to a reasonable default
        self.set_zoom(1.0);
    }

    /// Create a new empty PDF document
    pub fn create_empty(&mut self) -> Result<(), anyhow::Error> {
        // Create a minimal PDF with pdfium
        let pdfium = Pdfium::new(Pdfium::bind_to_system_library()?)?;
        let pdfium_arc = Arc::new(pdfium);

        // Create a new document with one empty page
        let doc = pdfium_arc.create_new_document()?;
        doc.pages().insert(0)?;

        *self.total_pages.write() = 1;
        *self.pdfium_doc.write() = Some(doc);
        *self.pdfium_lib.write() = Some(pdfium_arc);
        *self.current_page.write() = 0;
        *self.modified.write() = true;

        Ok(())
    }

    /// Get PDF bytes for unsaved documents
    pub fn get_pdf_bytes(&self) -> Option<Vec<u8>> {
        let doc_guard = self.pdfium_doc.read();
        let doc = doc_guard.as_ref()?;

        // Save to memory buffer
        let mut buffer = Vec::new();
        // Note: pdfium-render doesn't directly support saving to Vec<u8>
        // This would require a custom implementation or using a temp file
        None
    }

    // ==================== Page Reorganization ====================

    /// Reorder pages according to the given order (0-indexed page indices)
    /// Example: [2, 0, 1] moves page 3 to first, page 1 to second, page 2 to third
    pub fn reorder_pages(&mut self, new_order: Vec<u32>) -> Result<(), anyhow::Error> {
        let pdfium_lib = self.pdfium_lib.read();
        let lib = pdfium_lib.as_ref().ok_or(anyhow::anyhow!("pdfium not initialized"))?.clone();
        drop(pdfium_lib);

        let doc_guard = self.pdfium_doc.read();
        let doc = doc_guard.as_ref().ok_or(anyhow::anyhow!("PDF document not loaded"))?;

        let total = *self.total_pages.read();
        if new_order.len() != total as usize {
            return Err(anyhow::anyhow!("New order length must match total pages"));
        }
        // Validate all indices are unique and in range
        let mut seen = std::collections::HashSet::new();
        for &idx in &new_order {
            if idx >= total || !seen.insert(idx) {
                return Err(anyhow::anyhow!("Invalid page index in new order"));
            }
        }

        // Create new document with reordered pages
        let new_doc = lib.create_new_document()?;

        // Import pages in new order
        for &src_idx in &new_order {
            let src_page = &doc.pages()[src_idx as usize];
            // Copy page to new document
            new_doc.pages().insert_from_page(&mut new_doc.pages().len(), src_page)?;
        }

        // Copy annotations and form fields to match new page order
        self.reorder_annotations_and_fields(&new_order)?;

        // Replace document
        *self.pdfium_doc.write() = Some(new_doc);
        *self.modified.write() = true;

        Ok(())
    }

    /// Move a single page from one position to another
    pub fn move_page(&mut self, from: u32, to: u32) -> Result<(), anyhow::Error> {
        let total = *self.total_pages.read();
        if from >= total || to >= total {
            return Err(anyhow::anyhow!("Page index out of bounds"));
        }
        if from == to {
            return Ok(());
        }

        let mut order: Vec<u32> = (0..total).collect();
        let page = order.remove(from as usize);
        order.insert(to as usize, page);
        self.reorder_pages(order)
    }

    /// Delete pages at given indices (0-indexed)
    pub fn delete_pages(&mut self, indices: &[u32]) -> Result<(), anyhow::Error> {
        let total = *self.total_pages.read();
        if indices.is_empty() {
            return Ok(());
        }
        // Validate
        let mut unique = indices.to_vec();
        unique.sort_unstable();
        unique.dedup();
        for &idx in &unique {
            if idx >= total {
                return Err(anyhow::anyhow!("Page index {} out of bounds", idx));
            }
        }
        if unique.len() >= total as usize {
            return Err(anyhow::anyhow!("Cannot delete all pages"));
        }

        // Build new order excluding deleted pages
        let to_delete: std::collections::HashSet<u32> = unique.into_iter().collect();
        let new_order: Vec<u32> = (0..total).filter(|i| !to_delete.contains(i)).collect();

        let pdfium_lib = self.pdfium_lib.read();
        let lib = pdfium_lib.as_ref().ok_or(anyhow::anyhow!("pdfium not initialized"))?.clone();
        drop(pdfium_lib);

        let doc_guard = self.pdfium_doc.read();
        let doc = doc_guard.as_ref().ok_or(anyhow::anyhow!("PDF document not loaded"))?;

        let new_doc = lib.create_new_document()?;
        for &src_idx in &new_order {
            let src_page = &doc.pages()[src_idx as usize];
            new_doc.pages().insert_from_page(&mut new_doc.pages().len(), src_page)?;
        }

        self.reorder_annotations_and_fields(&new_order)?;
        *self.total_pages.write() = new_order.len() as u32;
        *self.pdfium_doc.write() = Some(new_doc);
        *self.modified.write() = true;

        // Adjust current page if needed
        let current = *self.current_page.read();
        if current >= new_order.len() as u32 {
            *self.current_page.write() = new_order.len().saturating_sub(1) as u32;
        }

        Ok(())
    }

    /// Rotate specific pages (90, 180, 270 degrees)
    pub fn rotate_pages(&mut self, indices: &[u32], rotation: i32) -> Result<(), anyhow::Error> {
        let doc_guard = self.pdfium_doc.read();
        let Some(doc) = doc_guard.as_ref() else {
            return Err(anyhow::anyhow!("PDF document not loaded"));
        };

        let rotation = rotation.rem_euclid(360);
        if rotation == 0 {
            return Ok(());
        }

        for &idx in indices {
            if let Some(page) = doc.pages().get(idx as usize) {
                page.set_rotation(rotation)?;
            }
        }
        *self.modified.write() = true;
        Ok(())
    }

    /// Insert blank page at position
    pub fn insert_blank_page(&mut self, at: u32) -> Result<(), anyhow::Error> {
        let total = *self.total_pages.read();
        if at > total {
            return Err(anyhow::anyhow!("Insert position out of bounds"));
        }

        let pdfium_lib = self.pdfium_lib.read();
        let lib = pdfium_lib.as_ref().ok_or(anyhow::anyhow!("pdfium not initialized"))?.clone();
        drop(pdfium_lib);

        let doc_guard = self.pdfium_doc.read();
        let doc = doc_guard.as_ref().ok_or(anyhow::anyhow!("PDF document not loaded"))?;

        let new_doc = lib.create_new_document()?;

        // Insert pages before position
        for i in 0..at {
            let src_page = &doc.pages()[i as usize];
            new_doc.pages().insert_from_page(&mut new_doc.pages().len(), src_page)?;
        }

        // Insert blank page
        new_doc.pages().insert(at as usize)?;

        // Insert remaining pages
        for i in at..total {
            let src_page = &doc.pages()[i as usize];
            new_doc.pages().insert_from_page(&mut new_doc.pages().len(), src_page)?;
        }

        let mut new_order = Vec::with_capacity(total as usize + 1);
        new_order.extend(0..at);
        new_order.push(u32::MAX); // Marker for new blank page
        new_order.extend(at..total);

        self.reorder_annotations_and_fields_with_blank(&new_order, at)?;
        *self.total_pages.write() = total + 1;
        *self.pdfium_doc.write() = Some(new_doc);
        *self.modified.write() = true;

        Ok(())
    }

    /// Extract pages to new PDF
    pub fn extract_pages(&self, indices: &[u32], output_path: &std::path::Path) -> Result<(), anyhow::Error> {
        let pdfium_lib = self.pdfium_lib.read();
        let lib = pdfium_lib.as_ref().ok_or(anyhow::anyhow!("pdfium not initialized"))?.clone();
        drop(pdfium_lib);

        let doc_guard = self.pdfium_doc.read();
        let doc = doc_guard.as_ref().ok_or(anyhow::anyhow!("PDF document not loaded"))?;

        let new_doc = lib.create_new_document()?;
        for &idx in indices {
            if let Some(src_page) = doc.pages().get(idx as usize) {
                new_doc.pages().insert_from_page(&mut new_doc.pages().len(), src_page)?;
            }
        }
        new_doc.save(output_path, PdfSaveFlags::default())?;
        Ok(())
    }

    /// Split PDF into multiple files (every N pages, or by ranges)
    pub fn split_pdf(&self, ranges: &[(u32, u32)], output_dir: &std::path::Path) -> Result<Vec<PathBuf>, anyhow::Error> {
        let pdfium_lib = self.pdfium_lib.read();
        let lib = pdfium_lib.as_ref().ok_or(anyhow::anyhow!("pdfium not initialized"))?.clone();
        drop(pdfium_lib);

        let doc_guard = self.pdfium_doc.read();
        let doc = doc_guard.as_ref().ok_or(anyhow::anyhow!("PDF document not loaded"))?;

        let mut outputs = Vec::new();
        for (i, &(start, end)) in ranges.iter().enumerate() {
            let new_doc = lib.create_new_document()?;
            for page_idx in start..=end.min(*self.total_pages.read() - 1) {
                if let Some(src_page) = doc.pages().get(page_idx as usize) {
                    new_doc.pages().insert_from_page(&mut new_doc.pages().len(), src_page)?;
                }
            }
            let output_path = output_dir.join(format!("split_{:03}.pdf", i + 1));
            new_doc.save(&output_path, PdfSaveFlags::default())?;
            outputs.push(output_path);
        }
        Ok(outputs)
    }

    // Helper: reorder annotations and form fields to match new page order
    fn reorder_annotations_and_fields(&mut self, new_order: &[u32]) -> Result<(), anyhow::Error> {
        // Reorder annotations
        let mut old_annotations = self.annotations.write();
        let mut new_annotations = Vec::with_capacity(new_order.len());
        for &src_idx in new_order {
            if let Some(page_annots) = old_annotations.get(src_idx as usize) {
                new_annotations.push(page_annots.clone());
            } else {
                new_annotations.push(Vec::new());
            }
        }
        *old_annotations = new_annotations;

        // Reorder form fields (update page numbers)
        let mut fields = self.form_fields.write();
        for field in fields.iter_mut() {
            if let Some(new_page) = new_order.iter().position(|&old| old == field.page) {
                field.page = new_page as u32;
            }
        }
        Ok(())
    }

    // Helper: reorder with blank page marker
    fn reorder_annotations_and_fields_with_blank(&mut self, new_order: &[u32], blank_at: u32) -> Result<(), anyhow::Error> {
        let mut old_annotations = self.annotations.write();
        let mut new_annotations = Vec::with_capacity(new_order.len());
        for (new_idx, &src_idx) in new_order.iter().enumerate() {
            if src_idx == u32::MAX {
                new_annotations.push(Vec::new()); // Blank page has no annotations
            } else if let Some(page_annots) = old_annotations.get(src_idx as usize) {
                new_annotations.push(page_annots.clone());
            } else {
                new_annotations.push(Vec::new());
            }
        }
        *old_annotations = new_annotations;

        // Reorder form fields
        let mut fields = self.form_fields.write();
        for field in fields.iter_mut() {
            if field.page >= blank_at {
                field.page += 1; // Shift pages after blank
            }
            // Update to new positions
            if let Some(new_page) = new_order.iter().position(|&old| old == field.page.saturating_sub(1)) {
                field.page = new_page as u32;
            }
        }
        Ok(())
    }

    pub fn annotations(&self, page: u32) -> Vec<PdfAnnotation> {
        self.annotations.read()
            .get(page as usize)
            .cloned()
            .unwrap_or_default()
    }

    pub fn add_annotation(&self, annotation: PdfAnnotation) {
        let page = annotation.page as usize;
        let mut annots = self.annotations.write();
        if page >= annots.len() {
            annots.resize(page + 1, Vec::new());
        }
        annots[page].push(annotation);
        *self.modified.write() = true;
    }

    pub fn remove_annotation(&self, page: u32, annotation_id: &str) -> bool {
        let mut annots = self.annotations.write();
        if let Some(page_annots) = annots.get_mut(page as usize) {
            let len_before = page_annots.len();
            page_annots.retain(|a| a.id != annotation_id);
            if page_annots.len() < len_before {
                *self.modified.write() = true;
                return true;
            }
        }
        false
    }

    pub fn update_annotation(&self, annotation_id: &str, properties: crate::modules::pdf::controller::PdfAnnotationProperties) -> bool {
        let mut annots = self.annotations.write();
        for page_annots in annots.iter_mut() {
            if let Some(annot) = page_annots.iter_mut().find(|a| a.id == annotation_id) {
                if let Some(color) = properties.color {
                    annot.color = [color[0] as f64, color[1] as f64, color[2] as f64, color[3] as f64];
                }
                if let Some(opacity) = properties.opacity {
                    annot.color[3] = opacity as f64;
                }
                if let Some(content) = properties.content {
                    annot.content = content;
                }
                if let Some(border_width) = properties.border_width {
                    annot.content = format!("{} border_width:{}", annot.content, border_width);
                }
                annot.modified = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs();
                *self.modified.write() = true;
                return true;
            }
        }
        false
    }

    /// Get all annotations across all pages
    pub fn get_all_annotations(&self) -> Vec<PdfAnnotation> {
        self.annotations.read().iter().flat_map(|page| page.clone()).collect()
    }

    pub fn form_fields(&self) -> Vec<PdfFormField> {
        self.form_fields.read().clone()
    }

    pub fn set_form_field_value(&self, field_id: &str, value: String) -> bool {
        let mut fields = self.form_fields.write();
        if let Some(field) = fields.iter_mut().find(|f| f.id == field_id) {
            field.value = value;
            *self.modified.write() = true;
            true
        } else {
            false
        }
    }
}

impl Default for PdfModel {
    fn default() -> Self {
        Self::new()
    }
}

impl Document for PdfModel {
    fn title(&self) -> String {
        self.title.read().clone()
    }

    fn document_type(&self) -> DocumentType {
        DocumentType::Pdf
    }

    fn path(&self) -> Option<PathBuf> {
        self.path.read().clone()
    }

    fn set_path(&mut self, path: PathBuf) {
        *self.path.write() = Some(path.clone());
        *self.title.write() = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled.pdf")
            .to_string();
        // Reload with pdfium
        let _ = self.load_with_pdfium();
    }

    fn is_modified(&self) -> bool {
        *self.modified.read()
    }

    fn save(&mut self) -> Result<(), anyhow::Error> {
        // Use incremental save to preserve PDF structure
        self.save_incremental()
    }

    fn save_as(&mut self, path: PathBuf) -> Result<(), anyhow::Error> {
        // Save to new path with all annotations
        self.save_as_with_annotations(&path)?;
        self.set_path(path);
        Ok(())
    }

    fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        // For PDF, export is just save
        if let Some(src) = self.path.read().clone() {
            // If we have annotations, save with them
            if self.pdfium_doc.read().is_some() {
                self.save_as_with_annotations(&path)?;
            } else {
                std::fs::copy(src, path)?;
            }
            Ok(())
        } else {
            Err(anyhow::anyhow!("No source PDF"))
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}