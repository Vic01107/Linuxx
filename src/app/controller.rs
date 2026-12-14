use crate::app::model::AppModel;
use crate::app::view::AppView;
use crate::core::{Document, DocumentType, TabId};
use crate::modules::writer::controller::WriterController;
use crate::modules::writer::view::WriterView;
use crate::modules::calc::controller::CalcController;
use crate::modules::calc::view::CalcView;
use crate::modules::impress::controller::ImpressController;
use crate::modules::impress::view::ImpressView;
use crate::modules::pdf::controller::PdfController;
use crate::modules::pdf::view::PdfView;
use adw::prelude::*;
use gtk4::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;

/// Application controller - coordinates model and view
pub struct AppController {
    model: Arc<AppModel>,
    view: AppView,
}

impl AppController {
    pub fn new(model: Arc<AppModel>, view: AppView) -> Arc<Self> {
        Arc::new(Self { model, view })
    }

    pub fn initialize(&self) {
        // Create a default writer tab on startup
        self.new_document();
    }

    /// Create a new document
    pub fn new_document(&self) {
        let doc_type = DocumentType::Writer; // Default to writer
        let tab_id = self.model.new_document(doc_type);
        self.create_tab_for_document(tab_id, doc_type);
    }

    /// Open a file
    pub fn open_file(&self, path: PathBuf) {
        match self.model.open_file(path.clone()) {
            Ok(tab_id) => {
                let doc_type = DocumentType::from_path(&path);
                self.create_tab_for_document(tab_id, doc_type);
            }
            Err(e) => {
                self.view.show_error(&format!("Failed to open file: {}", e));
            }
        }
    }

    /// Close a tab
    pub fn close_tab(&self, tab_id: TabId) {
        if self.model.close_tab(tab_id) {
            // Tab view will handle UI removal via close_request signal
        }
    }

    /// Save current document
    pub fn save_document(&self, tab_id: TabId) {
        if let Some(doc) = self.model.get_document(tab_id) {
            if doc.path().is_some() {
                if let Err(e) = doc.save() {
                    self.view.show_error(&format!("Save failed: {}", e));
                } else {
                    self.view.show_toast("Document saved");
                }
            } else {
                self.save_document_as(tab_id);
            }
        }
    }

    /// Save document as...
    pub fn save_document_as(&self, tab_id: TabId) {
        // TODO: Show file chooser dialog
        self.view.show_toast("Save As not yet implemented");
    }

    /// Export current document as PDF
    pub fn export_pdf(&self, tab_id: TabId) {
        // TODO: Implement PDF export
        self.view.show_toast("PDF export not yet implemented");
    }

    /// Create the appropriate tab widget for a document type
    fn create_tab_for_document(&self, tab_id: TabId, doc_type: DocumentType) {
        let (widget, title): (Box<dyn gtk4::prelude::WidgetExt>, String) = match doc_type {
            DocumentType::Writer => {
                let doc = self.model.get_document(tab_id).unwrap();
                let writer_model = doc
                    .as_any()
                    .downcast_ref::<crate::modules::writer::model::WriterModel>()
                    .unwrap();
                let writer_controller = Arc::new(WriterController::new(writer_model.clone()));
                let writer_view = WriterView::new(writer_controller.clone());
                writer_controller.set_view(writer_view.clone());
                (Box::new(writer_view.widget().clone()), "Writer".to_string())
            }
            DocumentType::Calc => {
                let doc = self.model.get_document(tab_id).unwrap();
                let calc_model = doc
                    .as_any()
                    .downcast_ref::<crate::modules::calc::model::CalcModel>()
                    .unwrap();
                let calc_controller = Arc::new(CalcController::new(calc_model.clone()));
                let calc_view = CalcView::new(calc_controller.clone());
                calc_controller.set_view(calc_view.clone());
                (Box::new(calc_view.widget().clone()), "Calc".to_string())
            }
            DocumentType::Impress => {
                let doc = self.model.get_document(tab_id).unwrap();
                let impress_model = doc
                    .as_any()
                    .downcast_ref::<crate::modules::impress::model::ImpressModel>()
                    .unwrap();
                let impress_controller = Arc::new(ImpressController::new(impress_model.clone()));
                let impress_view = ImpressView::new(impress_controller.clone());
                impress_controller.set_view(impress_view.clone());
                (Box::new(impress_view.widget().clone()), "Impress".to_string())
            }
            DocumentType::Pdf => {
                let doc = self.model.get_document(tab_id).unwrap();
                let pdf_model = doc
                    .as_any()
                    .downcast_ref::<crate::modules::pdf::model::PdfModel>()
                    .unwrap();
                let pdf_controller = Arc::new(PdfController::new(pdf_model.clone()));
                let pdf_view = PdfView::new(pdf_controller.clone());
                pdf_controller.set_view(pdf_view.clone());
                (Box::new(pdf_view.widget().clone()), "PDF".to_string())
            }
        };

        let page = self.view.add_tab(widget.as_ref(), &title, tab_id);

        // Update title when document changes
        let view = self.view.clone();
        let model = self.model.clone();
        page.connect_notify(Some("title"), move |page, _| {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = model.get_document(tab_id) {
                    view.tab_view().set_page_title(page, doc.title());
                }
            }
        });
    }

    /// Get model reference
    pub fn model(&self) -> &Arc<AppModel> {
        &self.model
    }

    /// Get view reference
    pub fn view(&self) -> &AppView {
        &self.view
    }
}