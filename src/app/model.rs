use crate::core::{Document, DocumentType, TabId};
use crate::modules::writer::model::WriterModel;
use crate::modules::calc::model::CalcModel;
use crate::modules::impress::model::ImpressModel;
use crate::modules::pdf::model::PdfModel;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Global application state
#[derive(Debug)]
pub struct AppModel {
    /// All open documents indexed by tab ID
    documents: RwLock<HashMap<TabId, Box<dyn Document>>>,
    /// Order of tabs in the notebook
    tab_order: RwLock<Vec<TabId>>,
    /// Currently active tab
    active_tab: RwLock<Option<TabId>>,
    /// Next tab ID to assign
    next_tab_id: RwLock<u64>,
    /// Recent files list (max 10)
    recent_files: RwLock<Vec<PathBuf>>,
    /// Application preferences
    preferences: RwLock<Preferences>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    pub theme: Theme,
    pub auto_save_interval: u64, // seconds
    pub show_line_numbers: bool,
    pub tab_width: u32,
    pub default_zoom: f64,
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            auto_save_interval: 300,
            show_line_numbers: true,
            tab_width: 4,
            default_zoom: 1.0,
            language: "es".to_string(),
        }
    }
}

impl AppModel {
    pub fn new() -> Self {
        Self {
            documents: RwLock::new(HashMap::new()),
            tab_order: RwLock::new(Vec::new()),
            active_tab: RwLock::new(None),
            next_tab_id: RwLock::new(1),
            recent_files: RwLock::new(Vec::new()),
            preferences: RwLock::new(Preferences::default()),
        }
    }

    /// Create a new document of the given type
    pub fn new_document(&self, doc_type: DocumentType) -> TabId {
        let tab_id = self.generate_tab_id();

        let document: Box<dyn Document> = match doc_type {
            DocumentType::Writer => Box::new(WriterModel::new()),
            DocumentType::Calc => Box::new(CalcModel::new()),
            DocumentType::Impress => Box::new(ImpressModel::new()),
            DocumentType::Pdf => Box::new(PdfModel::new()),
        };

        self.documents.write().insert(tab_id, document);
        self.tab_order.write().push(tab_id);
        *self.active_tab.write() = Some(tab_id);

        tab_id
    }

    /// Open an existing file
    pub fn open_file(&self, path: PathBuf) -> Result<TabId, anyhow::Error> {
        let doc_type = DocumentType::from_path(&path);
        let tab_id = self.generate_tab_id();

        let document: Box<dyn Document> = match doc_type {
            DocumentType::Writer => Box::new(WriterModel::from_file(&path)?),
            DocumentType::Calc => Box::new(CalcModel::from_file(&path)?),
            DocumentType::Impress => Box::new(ImpressModel::from_file(&path)?),
            DocumentType::Pdf => Box::new(PdfModel::from_file(&path)?),
        };

        self.documents.write().insert(tab_id, document);
        self.tab_order.write().push(tab_id);
        *self.active_tab.write() = Some(tab_id);
        self.add_recent_file(path);

        Ok(tab_id)
    }

    /// Close a tab
    pub fn close_tab(&self, tab_id: TabId) -> bool {
        let mut docs = self.documents.write();
        let mut order = self.tab_order.write();
        let mut active = self.active_tab.write();

        if docs.remove(&tab_id).is_none() {
            return false;
        }

        order.retain(|&id| id != tab_id);

        if *active == Some(tab_id) {
            *active = order.last().copied();
        }

        true
    }

    /// Get document by tab ID
    pub fn get_document(&self, tab_id: TabId) -> Option<Arc<dyn Document>> {
        self.documents.read().get(&tab_id).map(|d| Arc::clone(d))
    }

    /// Get active document
    pub fn get_active_document(&self) -> Option<Arc<dyn Document>> {
        let active = *self.active_tab.read();
        active.and_then(|id| self.get_document(id))
    }

    /// Set active tab
    pub fn set_active_tab(&self, tab_id: TabId) {
        if self.documents.read().contains_key(&tab_id) {
            *self.active_tab.write() = Some(tab_id);
        }
    }

    /// Get all tab IDs in order
    pub fn tab_order(&self) -> Vec<TabId> {
        self.tab_order.read().clone()
    }

    /// Get active tab ID
    pub fn active_tab(&self) -> Option<TabId> {
        *self.active_tab.read()
    }

    /// Generate unique tab ID
    fn generate_tab_id(&self) -> TabId {
        let mut next = self.next_tab_id.write();
        let id = TabId(*next);
        *next += 1;
        id
    }

    /// Add file to recent files
    fn add_recent_file(&self, path: PathBuf) {
        let mut recent = self.recent_files.write();
        recent.retain(|p| p != &path);
        recent.insert(0, path);
        recent.truncate(10);
    }

    /// Get recent files
    pub fn recent_files(&self) -> Vec<PathBuf> {
        self.recent_files.read().clone()
    }

    /// Get preferences
    pub fn preferences(&self) -> Preferences {
        self.preferences.read().clone()
    }

    /// Update preferences
    pub fn set_preferences(&self, prefs: Preferences) {
        *self.preferences.write() = prefs;
    }
}

impl Default for AppModel {
    fn default() -> Self {
        Self::new()
    }
}