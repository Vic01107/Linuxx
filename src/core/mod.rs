use crate::modules::writer::model::WriterModel;
use crate::modules::calc::model::CalcModel;
use crate::modules::impress::model::ImpressModel;
use crate::modules::pdf::model::PdfModel;
use std::any::Any;
use std::path::PathBuf;

/// Unique identifier for a tab/document
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

/// Document type enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentType {
    Writer,
    Calc,
    Impress,
    Pdf,
}

impl DocumentType {
    pub fn from_path(path: &PathBuf) -> Self {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        match extension.as_str() {
            "odt" | "doc" | "docx" | "txt" | "md" | "rtf" => DocumentType::Writer,
            "ods" | "xls" | "xlsx" | "csv" => DocumentType::Calc,
            "odp" | "ppt" | "pptx" => DocumentType::Impress,
            "pdf" => DocumentType::Pdf,
            _ => DocumentType::Writer, // Default
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DocumentType::Writer => "Writer",
            DocumentType::Calc => "Calc",
            DocumentType::Impress => "Impress",
            DocumentType::Pdf => "PDF",
        }
    }

    pub fn mime_types(&self) -> &'static [&'static str] {
        match self {
            DocumentType::Writer => &[
                "application/vnd.oasis.opendocument.text",
                "application/msword",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "text/plain",
                "text/markdown",
                "application/rtf",
            ],
            DocumentType::Calc => &[
                "application/vnd.oasis.opendocument.spreadsheet",
                "application/vnd.ms-excel",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "text/csv",
            ],
            DocumentType::Impress => &[
                "application/vnd.oasis.opendocument.presentation",
                "application/vnd.ms-powerpoint",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            ],
            DocumentType::Pdf => &["application/pdf"],
        }
    }
}

/// Core document trait - all document models implement this
pub trait Document: Send + Sync + std::fmt::Debug {
    /// Get document title (filename or "Untitled")
    fn title(&self) -> String;

    /// Get document type
    fn document_type(&self) -> DocumentType;

    /// Get file path if saved
    fn path(&self) -> Option<PathBuf>;

    /// Set file path
    fn set_path(&mut self, path: PathBuf);

    /// Check if document has unsaved changes
    fn is_modified(&self) -> bool;

    /// Save document to current path
    fn save(&mut self) -> Result<(), anyhow::Error>;

    /// Save document to new path
    fn save_as(&mut self, path: PathBuf) -> Result<(), anyhow::Error>;

    /// Export as PDF
    fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error>;

    /// Get as Any for downcasting
    fn as_any(&self) -> &dyn Any;

    /// Get as Any mut for downcasting
    fn as_any_mut(&mut self) -> &mut dyn Any;

    /// Get undo manager (optional)
    fn undo_manager(&self) -> Option<&dyn UndoManager> {
        None
    }
}

/// Undo/Redo manager trait
pub trait UndoManager: Send + Sync {
    fn undo(&self) -> bool;
    fn redo(&self) -> bool;
    fn can_undo(&self) -> bool;
    fn can_redo(&self) -> bool;
    fn push(&self, action: Box<dyn Command>);
}

/// Command pattern for undoable actions
pub trait Command: Send + Sync {
    fn execute(&mut self) -> Result<(), anyhow::Error>;
    fn undo(&mut self) -> Result<(), anyhow::Error>;
    fn description(&self) -> String;
}

/// Blanket implementation for Any downcasting
impl<T: Document + 'static> Document for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}