//! PDF Conversion Architecture
//!
//! Extensible framework for converting PDF to/from various formats.
//! Each converter implements the `DocumentConverter` trait.

use crate::core::{Document, DocumentType};
use crate::modules::pdf::model::{PdfModel, PdfAnnotation, PdfFormField};
use anyhow::{Result, Context};
use std::path::PathBuf;
use std::sync::Arc;
use async_trait::async_trait;

/// Conversion direction
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionDirection {
    /// PDF to target format
    FromPdf,
    /// Source format to PDF
    ToPdf,
}

/// Supported conversion formats
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ConversionFormat {
    // Document formats
    Docx,       // Microsoft Word
    Odp,        // OpenDocument Presentation
    Ods,        // OpenDocument Spreadsheet
    Pptx,       // Microsoft PowerPoint
    Xlsx,       // Microsoft Excel
    Txt,        // Plain text
    Rtf,        // Rich Text Format
    Html,       // HTML
    Md,         // Markdown

    // Image formats
    Png,
    Jpeg,
    Tiff,
    Bmp,
    Webp,

    // Other
    Xml,        // PDF XML (for debugging)
    Json,       // Structured PDF data
    Pdf,        // PDF (for OCR: making searchable PDF)
}

/// Conversion options
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ConversionOptions {
    /// Page range to convert (None = all pages)
    pub page_range: Option<PageRange>,
    /// DPI for image output
    pub dpi: Option<u32>,
    /// Image quality (0-100 for JPEG/WebP)
    pub quality: Option<u8>,
    /// Whether to include annotations in output
    pub include_annotations: bool,
    /// Whether to include form fields
    pub include_form_fields: bool,
    /// OCR language (for image-based PDFs)
    pub ocr_language: Option<String>,
    /// Password for encrypted PDFs
    pub password: Option<String>,
    /// Output directory (for multi-file outputs)
    pub output_dir: Option<PathBuf>,
}

/// Page range specification
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PageRange {
    /// All pages
    All,
    /// Specific pages (1-indexed)
    Pages(Vec<u32>),
    /// Range start..end (inclusive, 1-indexed)
    Range(u32, u32),
    /// Even pages only
    Even,
    /// Odd pages only
    Odd,
}

impl Default for PageRange {
    fn default() -> Self {
        Self::All
    }
}

/// Conversion result
#[derive(Debug, Clone)]
pub struct ConversionResult {
    /// Output file path(s)
    pub output_paths: Vec<PathBuf>,
    /// Conversion metadata
    pub metadata: ConversionMetadata,
    /// Warnings (non-fatal issues)
    pub warnings: Vec<String>,
}

/// Conversion metadata
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ConversionMetadata {
    pub source_format: String,
    pub target_format: String,
    pub pages_processed: u32,
    pub duration_ms: u64,
    pub output_size_bytes: u64,
}

/// Trait for document converters
#[async_trait]
pub trait DocumentConverter: Send + Sync {
    /// Unique identifier for this converter
    fn id(&self) -> &'static str;

    /// Human-readable name
    fn name(&self) -> &'static str;

    /// Supported conversion direction
    fn direction(&self) -> ConversionDirection;

    /// Source format
    fn source_format(&self) -> ConversionFormat;

    /// Target format
    fn target_format(&self) -> ConversionFormat;

    /// Check if this converter is available (dependencies installed)
    fn is_available(&self) -> bool;

    /// Get required external dependencies
    fn dependencies(&self) -> Vec<&'static str>;

    /// Convert document
    async fn convert(
        &self,
        source: &PdfModel,
        options: &ConversionOptions,
    ) -> Result<ConversionResult>;

    /// Get supported options for UI
    fn supported_options(&self) -> ConversionOptions {
        ConversionOptions::default()
    }
}

/// Converter registry - manages all available converters
pub struct ConverterRegistry {
    converters: Vec<Box<dyn DocumentConverter>>,
}

impl ConverterRegistry {
    pub fn new() -> Self {
        Self { converters: Vec::new() }
    }

    /// Register a converter
    pub fn register(&mut self, converter: Box<dyn DocumentConverter>) {
        self.converters.push(converter);
    }

    /// Get all converters
    pub fn all(&self) -> &[Box<dyn DocumentConverter>] {
        &self.converters
    }

    /// Get converters for a specific direction
    pub fn for_direction(&self, direction: ConversionDirection) -> Vec<&dyn DocumentConverter> {
        self.converters
            .iter()
            .filter(|c| c.direction() == direction)
            .map(|c| c.as_ref())
            .collect()
    }

    /// Get converter by ID
    pub fn get(&self, id: &str) -> Option<&dyn DocumentConverter> {
        self.converters.iter().find(|c| c.id() == id).map(|c| c.as_ref())
    }

    /// Get available converters for direction
    pub fn available_for_direction(&self, direction: ConversionDirection) -> Vec<&dyn DocumentConverter> {
        self.for_direction(direction)
            .into_iter()
            .filter(|c| c.is_available())
            .collect()
    }
}

impl Default for ConverterRegistry {
    fn default() -> Self {
        let mut registry = Self::new();

        // Register built-in converters (PDF -> Image, PDF -> Text, etc.)
        registry.register(Box::new(PdfToImageConverter));
        registry.register(Box::new(PdfToTextConverter));
        registry.register(Box::new(PdfToJsonConverter));

        // Conditionally register converters that need external deps
        #[cfg(feature = "docx")]
        registry.register(Box::new(PdfToDocxConverter));

        #[cfg(feature = "ocr")]
        registry.register(Box::new(OcrConverter));

        registry
    }
}

/// Built-in: PDF to Images (PNG, JPEG, TIFF, etc.)
pub struct PdfToImageConverter;

#[async_trait]
impl DocumentConverter for PdfToImageConverter {
    fn id(&self) -> &'static str { "pdf_to_image" }
    fn name(&self) -> &'static str { "PDF to Images" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::FromPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Png } // Default
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Png }
    fn is_available(&self) -> bool { true } // Uses pdfium
    fn dependencies(&self) -> Vec<&'static str> { vec!["pdfium"] }

    async fn convert(
        &self,
        source: &PdfModel,
        options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        let start = std::time::Instant::now();
        let dpi = options.dpi.unwrap_or(150);
        let format = match options.page_range {
            Some(PageRange::All) | None => "all pages",
            _ => "selected pages",
        };

        let doc_guard = source.pdfium_doc.read();
        let doc = doc_guard.as_ref().context("PDF not loaded in pdfium")?;

        let pages_to_render = self.resolve_page_range(&options.page_range, source.total_pages());
        let output_dir = options.output_dir.clone()
            .unwrap_or_else(|| std::env::temp_dir().join("pdf_conversion"));

        std::fs::create_dir_all(&output_dir)?;

        let mut output_paths = Vec::new();
        let mut total_size = 0u64;

        for (i, &page_idx) in pages_to_render.iter().enumerate() {
            if let Some(page) = doc.pages().get(page_idx as usize) {
                // Render page to bitmap using pdfium
                let width = (page.width() * dpi as f64 / 72.0) as i32;
                let height = (page.height() * dpi as f64 / 72.0) as i32;

                let mut bitmap = pdfium_render::prelude::PdfBitmap::new(width, height, false)?;
                bitmap.fill_rect(0, 0, width, height, 0xFFFFFFFF)?;
                page.render_with_config(
                    &mut bitmap,
                    0, 0, width, height,
                    pdfium_render::prelude::PdfRenderConfig::new()
                        .rotate(pdfium_render::prelude::PdfRotation::Rotate0)
                )?;

                // Save as PNG
                let output_path = output_dir.join(format!("page_{:04}.png", i + 1));
                bitmap.save_png(&output_path)?;

                let size = std::fs::metadata(&output_path)?.len();
                total_size += size;
                output_paths.push(output_path);
            }
        }

        Ok(ConversionResult {
            output_paths,
            metadata: ConversionMetadata {
                source_format: "PDF".to_string(),
                target_format: "PNG".to_string(),
                pages_processed: pages_to_render.len() as u32,
                duration_ms: start.elapsed().as_millis() as u64,
                output_size_bytes: total_size,
            },
            warnings: Vec::new(),
        })
    }

    fn supported_options(&self) -> ConversionOptions {
        ConversionOptions {
            page_range: Some(PageRange::All),
            dpi: Some(150),
            quality: None,
            include_annotations: true,
            include_form_fields: false,
            ocr_language: None,
            password: None,
            output_dir: None,
        }
    }
}

impl PdfToImageConverter {
    fn resolve_page_range(&self, range: &Option<PageRange>, total: u32) -> Vec<u32> {
        match range {
            Some(PageRange::All) | None => (0..total).collect(),
            Some(PageRange::Pages(pages)) => pages.iter().map(|p| p.saturating_sub(1)).collect(),
            Some(PageRange::Range(start, end)) => {
                let s = start.saturating_sub(1);
                let e = end.min(total).saturating_sub(1);
                (s..=e).collect()
            }
            Some(PageRange::Even) => (1..total).step_by(2).collect(),
            Some(PageRange::Odd) => (0..total).step_by(2).collect(),
        }
    }
}

/// Built-in: PDF to Plain Text
pub struct PdfToTextConverter;

#[async_trait]
impl DocumentConverter for PdfToTextConverter {
    fn id(&self) -> &'static str { "pdf_to_text" }
    fn name(&self) -> &'static str { "PDF to Plain Text" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::FromPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Txt }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Txt }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["pdfium"] }

    async fn convert(
        &self,
        source: &PdfModel,
        options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        let start = std::time::Instant::now();

        let doc_guard = source.pdfium_doc.read();
        let doc = doc_guard.as_ref().context("PDF not loaded in pdfium")?;

        let pages_to_extract = self.resolve_page_range(&options.page_range, source.total_pages());
        let mut text = String::new();

        for &page_idx in &pages_to_extract {
            if let Some(page) = doc.pages().get(page_idx as usize) {
                let page_text = page.text().context("Failed to extract text")?;
                text.push_str(&format!("--- Page {} ---\n", page_idx + 1));
                text.push_str(&page_text);
                text.push_str("\n\n");
            }
        }

        let output_dir = options.output_dir.clone()
            .unwrap_or_else(|| std::env::temp_dir().join("pdf_conversion"));
        std::fs::create_dir_all(&output_dir)?;

        let output_path = output_dir.join("extracted_text.txt");
        std::fs::write(&output_path, &text)?;

        let size = text.len() as u64;

        Ok(ConversionResult {
            output_paths: vec![output_path],
            metadata: ConversionMetadata {
                source_format: "PDF".to_string(),
                target_format: "TXT".to_string(),
                pages_processed: pages_to_extract.len() as u32,
                duration_ms: start.elapsed().as_millis() as u64,
                output_size_bytes: size,
            },
            warnings: Vec::new(),
        })
    }
}

impl PdfToTextConverter {
    fn resolve_page_range(&self, range: &Option<PageRange>, total: u32) -> Vec<u32> {
        match range {
            Some(PageRange::All) | None => (0..total).collect(),
            Some(PageRange::Pages(pages)) => pages.iter().map(|p| p.saturating_sub(1)).collect(),
            Some(PageRange::Range(start, end)) => {
                let s = start.saturating_sub(1);
                let e = end.min(total).saturating_sub(1);
                (s..=e).collect()
            }
            Some(PageRange::Even) => (1..total).step_by(2).collect(),
            Some(PageRange::Odd) => (0..total).step_by(2).collect(),
        }
    }
}

/// Built-in: PDF to JSON (structured data)
pub struct PdfToJsonConverter;

#[async_trait]
impl DocumentConverter for PdfToJsonConverter {
    fn id(&self) -> &'static str { "pdf_to_json" }
    fn name(&self) -> &'static str { "PDF to JSON (Structured)" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::FromPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Json }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Json }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["pdfium"] }

    async fn convert(
        &self,
        source: &PdfModel,
        options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        let start = std::time::Instant::now();

        let doc_guard = source.pdfium_doc.read();
        let doc = doc_guard.as_ref().context("PDF not loaded in pdfium")?;

        let pages_to_extract = self.resolve_page_range(&options.page_range, source.total_pages());

        #[derive(serde::Serialize)]
        struct PageData {
            page_number: u32,
            width: f64,
            height: f64,
            text: String,
            annotations: Vec<PdfAnnotation>,
            form_fields: Vec<PdfFormField>,
        }

        #[derive(serde::Serialize)]
        struct PdfJson {
            title: String,
            total_pages: u32,
            pages: Vec<PageData>,
        }

        let mut pages_data = Vec::new();
        for &page_idx in &pages_to_extract {
            if let Some(page) = doc.pages().get(page_idx as usize) {
                let text = page.text().unwrap_or_default();
                let annotations = source.annotations(page_idx);
                let form_fields = source.form_fields()
                    .into_iter()
                    .filter(|f| f.page == page_idx)
                    .collect();

                pages_data.push(PageData {
                    page_number: page_idx + 1,
                    width: page.width(),
                    height: page.height(),
                    text,
                    annotations,
                    form_fields,
                });
            }
        }

        let pdf_json = PdfJson {
            title: source.title(),
            total_pages: source.total_pages(),
            pages: pages_data,
        };

        let json = serde_json::to_string_pretty(&pdf_json)?;

        let output_dir = options.output_dir.clone()
            .unwrap_or_else(|| std::env::temp_dir().join("pdf_conversion"));
        std::fs::create_dir_all(&output_dir)?;

        let output_path = output_dir.join("pdf_data.json");
        std::fs::write(&output_path, &json)?;

        let size = json.len() as u64;

        Ok(ConversionResult {
            output_paths: vec![output_path],
            metadata: ConversionMetadata {
                source_format: "PDF".to_string(),
                target_format: "JSON".to_string(),
                pages_processed: pages_to_extract.len() as u32,
                duration_ms: start.elapsed().as_millis() as u64,
                output_size_bytes: size,
            },
            warnings: Vec::new(),
        })
    }
}

impl PdfToJsonConverter {
    fn resolve_page_range(&self, range: &Option<PageRange>, total: u32) -> Vec<u32> {
        match range {
            Some(PageRange::All) | None => (0..total).collect(),
            Some(PageRange::Pages(pages)) => pages.iter().map(|p| p.saturating_sub(1)).collect(),
            Some(PageRange::Range(start, end)) => {
                let s = start.saturating_sub(1);
                let e = end.min(total).saturating_sub(1);
                (s..=e).collect()
            }
            Some(PageRange::Even) => (1..total).step_by(2).collect(),
            Some(PageRange::Odd) => (0..total).step_by(2).collect(),
        }
    }
}

// ========================================================================
// PLACEHOLDER CONVERTERS - Require external dependencies (feature-gated)
// ========================================================================

/// PDF to DOCX (requires docx-rs, lopdf, or similar)
#[cfg(feature = "docx")]
pub struct PdfToDocxConverter;

#[cfg(feature = "docx")]
#[async_trait]
impl DocumentConverter for PdfToDocxConverter {
    fn id(&self) -> &'static str { "pdf_to_docx" }
    fn name(&self) -> &'static str { "PDF to Word (DOCX)" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::FromPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Docx }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Docx }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["pdfium", "docx-rs", "lopdf"] }

    async fn convert(
        &self,
        _source: &PdfModel,
        _options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        // TODO: Implement using:
        // 1. Extract text with positions from pdfium
        // 2. Detect layout (columns, tables, headers/footers)
        // 3. Reconstruct document structure
        // 4. Generate DOCX with docx-rs
        Err(anyhow::anyhow!("PDF to DOCX conversion not yet implemented. Enable 'docx' feature and implement layout analysis."))
    }
}

/// Word (DOCX) to PDF
#[cfg(feature = "docx")]
pub struct DocxToPdfConverter;

#[cfg(feature = "docx")]
#[async_trait]
impl DocumentConverter for DocxToPdfConverter {
    fn id(&self) -> &'static str { "docx_to_pdf" }
    fn name(&self) -> &'static str { "Word to PDF" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::ToPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Docx }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Docx }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["docx-rs", "printpdf", "cairo"] }

    async fn convert(
        &self,
        _source: &PdfModel,
        _options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        // TODO: Implement using:
        // 1. Parse DOCX with docx-rs
        // 2. Render via Writer model or printpdf
        // 3. Output PDF
        Err(anyhow::anyhow!("DOCX to PDF conversion not yet implemented"))
    }
}

/// OCR Converter (requires tesseract or similar)
#[cfg(feature = "ocr")]
pub struct OcrConverter;

#[cfg(feature = "ocr")]
#[async_trait]
impl DocumentConverter for OcrConverter {
    fn id(&self) -> &'static str { "pdf_to_ocr" }
    fn name(&self) -> &'static str { "PDF OCR (Searchable PDF)" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::FromPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Pdf }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Pdf }
    fn is_available(&self) -> bool {
        // Check if tesseract is available
        std::process::Command::new("tesseract")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    fn dependencies(&self) -> Vec<&'static str> { vec!["tesseract", "leptonica", "pdfium"] }

    async fn convert(
        &self,
        _source: &PdfModel,
        _options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        // TODO: Implement using:
        // 1. Render PDF pages to images (pdfium)
        // 2. Run tesseract OCR on each image
        // 3. Create searchable PDF with text layer
        Err(anyhow::anyhow!("OCR conversion not yet implemented"))
    }
}

/// PPTX to PDF
#[cfg(feature = "pptx")]
pub struct PptxToPdfConverter;

#[cfg(feature = "pptx")]
#[async_trait]
impl DocumentConverter for PptxToPdfConverter {
    fn id(&self) -> &'static str { "pptx_to_pdf" }
    fn name(&self) -> &'static str { "PowerPoint to PDF" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::ToPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Pptx }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Pptx }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["pptx-rs", "cairo"] }

    async fn convert(
        &self,
        _source: &PdfModel,
        _options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        Err(anyhow::anyhow!("PPTX to PDF not yet implemented"))
    }
}

/// XLSX to PDF
#[cfg(feature = "xlsx")]
pub struct XlsxToPdfConverter;

#[cfg(feature = "xlsx")]
#[async_trait]
impl DocumentConverter for XlsxToPdfConverter {
    fn id(&self) -> &'static str { "xlsx_to_pdf" }
    fn name(&self) -> &'static str { "Excel to PDF" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::ToPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Xlsx }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Xlsx }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["calamine", "xlsxwriter", "cairo"] }

    async fn convert(
        &self,
        _source: &PdfModel,
        _options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        Err(anyhow::anyhow!("XLSX to PDF not yet implemented"))
    }
}

/// Image to PDF (for scanned documents)
pub struct ImageToPdfConverter;

#[async_trait]
impl DocumentConverter for ImageToPdfConverter {
    fn id(&self) -> &'static str { "image_to_pdf" }
    fn name(&self) -> &'static str { "Images to PDF" }
    fn direction(&self) -> ConversionDirection { ConversionDirection::ToPdf }
    fn source_format(&self) -> ConversionFormat { ConversionFormat::Png }
    fn target_format(&self) -> ConversionFormat { ConversionFormat::Png }
    fn is_available(&self) -> bool { true }
    fn dependencies(&self) -> Vec<&'static str> { vec!["pdfium", "image"] }

    async fn convert(
        &self,
        _source: &PdfModel,
        _options: &ConversionOptions,
    ) -> Result<ConversionResult> {
        // TODO: Implement using pdfium to create PDF from images
        Err(anyhow::anyhow!("Image to PDF not yet implemented"))
    }
}

// Re-export for convenience
pub use self::ConversionDirection;
pub use self::ConversionFormat;
pub use self::ConversionOptions;
pub use self::PageRange;
pub use self::ConversionResult;
pub use self::ConversionMetadata;
pub use self::DocumentConverter;
pub use self::ConverterRegistry;