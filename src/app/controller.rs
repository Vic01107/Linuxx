use crate::app::model::AppModel;
use crate::app::view::AppView;
use crate::core::{Document, DocumentType, TabId};
use crate::modules::writer::controller::WriterController;
use crate::modules::writer::view::WriterView;
use crate::modules::writer::pdf_export::export_writer_to_pdf;
use crate::modules::calc::controller::CalcController;
use crate::modules::calc::view::CalcView;
use crate::modules::calc::pdf_export::export_calc_to_pdf;
use crate::modules::impress::controller::ImpressController;
use crate::modules::impress::view::ImpressView;
use crate::modules::impress::pdf_export::export_impress_to_pdf;
use crate::modules::pdf::controller::PdfController;
use crate::modules::pdf::view::PdfView;
use crate::modules::pdf::model::PdfModel;
use crate::modules::pdf::conversion::{ConversionFormat, ConversionOptions, PageRange};
use crate::app::pdf_dialogs::{
    PageReorderDialog, MovePageDialog, DeletePagesDialog, RotatePagesDialog,
    InsertBlankPageDialog, ExtractPagesDialog, SplitPdfDialog,
    ConvertToImageDialog, ConvertToTextDialog, ConvertToJsonDialog,
    CompressPdfDialog, MergePdfsDialog,
    #[cfg(feature = "docx")] ConvertFromDocxDialog,
    #[cfg(feature = "ocr")] OcrDialog,
    ConvertFromImagesDialog,
};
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
        if let Some(doc) = self.model.get_document(tab_id) {
            let doc_type = doc.document_type();
            match doc_type {
                DocumentType::Writer => {
                    if let Some(writer_model) = doc.as_any().downcast_ref::<crate::modules::writer::model::WriterModel>() {
                        // Show file chooser for PDF export
                        self.show_export_pdf_dialog(writer_model.clone(), tab_id);
                    }
                }
                DocumentType::Calc => {
                    if let Some(calc_model) = doc.as_any().downcast_ref::<crate::modules::calc::model::CalcModel>() {
                        self.show_export_calc_pdf_dialog(calc_model.clone());
                    }
                }
                DocumentType::Impress => {
                    if let Some(impress_model) = doc.as_any().downcast_ref::<crate::modules::impress::model::ImpressModel>() {
                        self.show_export_impress_pdf_dialog(impress_model.clone());
                    }
                }
                DocumentType::Pdf => {
                    self.view.show_toast("PDF is already a PDF format");
                }
            }
        }
    }

    /// Show export PDF dialog for Writer
    fn show_export_pdf_dialog(&self, writer_model: Arc<crate::modules::writer::model::WriterModel>, tab_id: TabId) {
        let view = self.view.clone();

        // Use a simple file dialog for now
        let file_dialog = gtk4::FileDialog::new();
        file_dialog.set_title("Export as PDF");
        file_dialog.set_default_name("document.pdf");

        let filters = gio::ListStore::new(gtk4::FileFilter::static_type());
        let filter = gtk4::FileFilter::new();
        filter.set_name(Some("PDF Files"));
        filter.add_mime_type("application/pdf");
        filter.add_pattern("*.pdf");
        filters.append(&filter);
        file_dialog.set_filters(Some(&filters));

        if let Some(window) = view.window() {
            file_dialog.save(Some(&window), None::<&gio::Cancellable>, move |result| {
                match result {
                    Ok(file) => {
                        if let Ok(path) = file.path() {
                            // Run export in background
                            let writer_model = writer_model.clone();
                            glib::spawn_future_local(async move {
                                match export_writer_to_pdf(writer_model, &path) {
                                    Ok(()) => {
                                        view.show_toast(&format!("Exported to {}", path.display()));
                                    }
                                    Err(e) => {
                                        view.show_error(&format!("Export failed: {}", e));
                                    }
                                }
                            });
                        }
                    }
                    Err(_) => {
                        // User cancelled
                    }
                }
            });
        }
    }

    /// Show export PDF dialog for Calc
    fn show_export_calc_pdf_dialog(&self, calc_model: Arc<crate::modules::calc::model::CalcModel>) {
        let view = self.view.clone();

        let file_dialog = gtk4::FileDialog::new();
        file_dialog.set_title("Export Spreadsheet as PDF");
        file_dialog.set_default_name("spreadsheet.pdf");

        let filters = gio::ListStore::new(gtk4::FileFilter::static_type());
        let filter = gtk4::FileFilter::new();
        filter.set_name(Some("PDF Files"));
        filter.add_mime_type("application/pdf");
        filter.add_pattern("*.pdf");
        filters.append(&filter);
        file_dialog.set_filters(Some(&filters));

        if let Some(window) = view.window() {
            file_dialog.save(Some(&window), None::<&gio::Cancellable>, move |result| {
                match result {
                    Ok(file) => {
                        if let Ok(path) = file.path() {
                            let calc_model = calc_model.clone();
                            glib::spawn_future_local(async move {
                                match export_calc_to_pdf(calc_model, &path, 0) {
                                    Ok(()) => {
                                        view.show_toast(&format!("Exported to {}", path.display()));
                                    }
                                    Err(e) => {
                                        view.show_error(&format!("Export failed: {}", e));
                                    }
                                }
                            });
                        }
                    }
                    Err(_) => {
                        // User cancelled
                    }
                }
            });
        }
    }

    /// Show export PDF dialog for Impress
    fn show_export_impress_pdf_dialog(&self, impress_model: Arc<crate::modules::impress::model::ImpressModel>) {
        let view = self.view.clone();

        let file_dialog = gtk4::FileDialog::new();
        file_dialog.set_title("Export Presentation as PDF");
        file_dialog.set_default_name("presentation.pdf");

        let filters = gio::ListStore::new(gtk4::FileFilter::static_type());
        let filter = gtk4::FileFilter::new();
        filter.set_name(Some("PDF Files"));
        filter.add_mime_type("application/pdf");
        filter.add_pattern("*.pdf");
        filters.append(&filter);
        file_dialog.set_filters(Some(&filters));

        if let Some(window) = view.window() {
            file_dialog.save(Some(&window), None::<&gio::Cancellable>, move |result| {
                match result {
                    Ok(file) => {
                        if let Ok(path) = file.path() {
                            let impress_model = impress_model.clone();
                            glib::spawn_future_local(async move {
                                match export_impress_to_pdf(impress_model, &path) {
                                    Ok(()) => {
                                        view.show_toast(&format!("Exported to {}", path.display()));
                                    }
                                    Err(e) => {
                                        view.show_error(&format!("Export failed: {}", e));
                                    }
                                }
                            });
                        }
                    }
                    Err(_) => {
                        // User cancelled
                    }
                }
            });
        }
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

    // ==================== PDF Page Reorganization Handlers ====================

    /// Handle PDF page reorder action
    pub fn handle_pdf_reorder(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        // Create a dialog for reordering pages
                        self.show_pdf_reorder_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF move page action
    pub fn handle_pdf_move_page(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_move_page_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF delete pages action
    pub fn handle_pdf_delete_pages(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_delete_pages_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF rotate pages action
    pub fn handle_pdf_rotate_pages(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_rotate_pages_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF insert blank page action
    pub fn handle_pdf_insert_blank(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_insert_blank_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF extract pages action
    pub fn handle_pdf_extract(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_extract_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF split action
    pub fn handle_pdf_split(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_split_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    // ==================== PDF Conversion Handlers ====================

    /// Handle PDF convert to image
    pub fn handle_pdf_convert_to_image(&self, format: ConversionFormat) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_convert_image_dialog(pdf_model.clone(), format);
                    }
                }
            }
        }
    }

    /// Handle PDF convert to text
    pub fn handle_pdf_convert_to_text(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_convert_text_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF convert to JSON
    pub fn handle_pdf_convert_to_json(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_convert_json_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    #[cfg(feature = "docx")]
    /// Handle PDF convert to DOCX
    pub fn handle_pdf_convert_to_docx(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_convert_docx_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    #[cfg(feature = "docx")]
    /// Handle PDF convert from DOCX
    pub fn handle_pdf_convert_from_docx(&self) {
        self.view.show_toast("DOCX to PDF conversion - select a DOCX file to convert");
        // TODO: Implement file picker for DOCX source
    }

    #[cfg(feature = "pptx")]
    /// Handle PDF convert from PPTX
    pub fn handle_pdf_convert_from_pptx(&self) {
        self.view.show_toast("PPTX to PDF conversion - select a PPTX file to convert");
        // TODO: Implement file picker for PPTX source
    }

    #[cfg(feature = "xlsx")]
    /// Handle PDF convert from XLSX
    pub fn handle_pdf_convert_from_xlsx(&self) {
        self.view.show_toast("XLSX to PDF conversion - select an XLSX file to convert");
        // TODO: Implement file picker for XLSX source
    }

    /// Handle PDF convert from images
    pub fn handle_pdf_convert_from_images(&self) {
        self.view.show_toast("Images to PDF conversion - select images to convert");
        // TODO: Implement file picker for image sources
    }

    /// Handle PDF compress
    pub fn handle_pdf_compress(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_compress_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Handle PDF merge
    pub fn handle_pdf_merge(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_merge_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    /// Show compress PDF dialog
    fn show_pdf_compress_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = CompressPdfDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |quality, output_path, remove_unused, downsample_images, image_dpi| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.compress_pdf(quality, &output_path, remove_unused, downsample_images, image_dpi).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("PDF compressed: {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Compression failed: {}", e));
                    }
                }
            });
        });
    }

    /// Show merge PDFs dialog
    fn show_pdf_merge_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = MergePdfsDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |files, output_path| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.merge_pdfs(&files, &output_path).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("PDFs merged: {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Merge failed: {}", e));
                    }
                }
            });
        });
    }

    #[cfg(feature = "ocr")]
    /// Handle PDF OCR
    pub fn handle_pdf_ocr(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<crate::modules::pdf::model::PdfModel>() {
                        self.show_pdf_ocr_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    // ==================== PDF Dialog Helpers ====================

    /// Show page reorder dialog with drag-and-drop
    fn show_pdf_reorder_dialog(&self, pdf_model: Arc<PdfModel>) {
        let total = pdf_model.total_pages();
        if total <= 1 {
            self.view.show_toast("Cannot reorder: PDF has only one page");
            return;
        }

        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = PageReorderDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |new_order| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &new_order[0]);
            if let Err(e) = pdf_controller.reorder_pages(new_order) {
                view_clone.show_error(&format!("Reorder failed: {}", e));
            } else {
                view_clone.show_toast("Pages reordered successfully");
            }
        });
    }

    /// Show move page dialog
    fn show_pdf_move_page_dialog(&self, pdf_model: Arc<PdfModel>) {
        let total = pdf_model.total_pages();
        if total <= 1 {
            self.view.show_toast("Cannot move: PDF has only one page");
            return;
        }

        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = MovePageDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |from, to| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &from);
            if let Err(e) = pdf_controller.move_page(from, to) {
                view_clone.show_error(&format!("Move failed: {}", e));
            } else {
                view_clone.show_toast("Page moved successfully");
            }
        });
    }

    /// Show delete pages dialog
    fn show_pdf_delete_pages_dialog(&self, pdf_model: Arc<PdfModel>) {
        let total = pdf_model.total_pages();
        if total <= 1 {
            self.view.show_toast("Cannot delete: PDF must have at least one page");
            return;
        }

        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = DeletePagesDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |indices| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &indices[0]);
            if let Err(e) = pdf_controller.delete_pages(&indices) {
                view_clone.show_error(&format!("Delete failed: {}", e));
            } else {
                view_clone.show_toast(&format!("Deleted {} pages", indices.len()));
            }
        });
    }

    /// Show rotate pages dialog
    fn show_pdf_rotate_pages_dialog(&self, pdf_model: Arc<PdfModel>) {
        let total = pdf_model.total_pages();
        if total == 0 {
            self.view.show_toast("No pages to rotate");
            return;
        }

        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = RotatePagesDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |indices, rotation| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &indices[0]);
            if let Err(e) = pdf_controller.rotate_pages(&indices, rotation) {
                view_clone.show_error(&format!("Rotate failed: {}", e));
            } else {
                view_clone.show_toast(&format!("Rotated {} pages by {}°", indices.len(), rotation));
            }
        });
    }

    /// Show insert blank page dialog
    fn show_pdf_insert_blank_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = InsertBlankPageDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |at| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &at);
            if let Err(e) = pdf_controller.insert_blank_page(at) {
                view_clone.show_error(&format!("Insert failed: {}", e));
            } else {
                view_clone.show_toast("Blank page inserted successfully");
            }
        });
    }

    /// Show extract pages dialog
    fn show_pdf_extract_dialog(&self, pdf_model: Arc<PdfModel>) {
        let total = pdf_model.total_pages();
        if total == 0 {
            self.view.show_toast("No pages to extract");
            return;
        }

        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = ExtractPagesDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |indices, output_path| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &indices[0]);
            if let Err(e) = pdf_controller.extract_pages(&indices, &output_path) {
                view_clone.show_error(&format!("Extract failed: {}", e));
            } else {
                view_clone.show_toast(&format!("Extracted {} pages to {}", indices.len(), output_path.display()));
            }
        });
    }

    /// Show split PDF dialog
    fn show_pdf_split_dialog(&self, pdf_model: Arc<PdfModel>) {
        let total = pdf_model.total_pages();
        if total <= 1 {
            self.view.show_toast("Cannot split: PDF has only one page");
            return;
        }

        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = SplitPdfDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |ranges, output_dir| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &ranges[0].0);
            match pdf_controller.split_pdf(&ranges, &output_dir) {
                Ok(files) => {
                    view_clone.show_toast(&format!("Split into {} files in {}", files.len(), output_dir.display()));
                }
                Err(e) => {
                    view_clone.show_error(&format!("Split failed: {}", e));
                }
            }
        });
    }

    /// Show convert to image dialog
    fn show_pdf_convert_image_dialog(&self, pdf_model: Arc<PdfModel>, format: ConversionFormat) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = ConvertToImageDialog::new(format, pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |format, options| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.convert_to(format, options).await {
                    Ok(result) => {
                        let paths: Vec<String> = result.output_paths.iter()
                            .map(|p| p.display().to_string())
                            .collect();
                        view_clone.show_toast(&format!("Converted to {} files: {}", paths.len(), paths.join(", ")));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Conversion failed: {}", e));
                    }
                }
            });
        });
    }

    /// Show convert to text dialog
    fn show_pdf_convert_text_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = ConvertToTextDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |options, output_path| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.convert_to(ConversionFormat::Txt, options).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("Text saved to {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Conversion failed: {}", e));
                    }
                }
            });
        });
    }

    /// Show convert to JSON dialog
    fn show_pdf_convert_json_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = ConvertToJsonDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |options, output_path| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.convert_to(ConversionFormat::Json, options).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("JSON saved to {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Conversion failed: {}", e));
                    }
                }
            });
        });
    }

    #[cfg(feature = "docx")]
    /// Show convert to DOCX dialog
    fn show_pdf_convert_docx_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = ConvertToImageDialog::new(ConversionFormat::Docx, pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |_format, options| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.convert_to(ConversionFormat::Docx, options).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("DOCX saved to {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Conversion failed: {}", e));
                    }
                }
            });
        });
    }

    #[cfg(feature = "docx")]
    /// Handle PDF convert from DOCX
    pub fn handle_pdf_convert_from_docx(&self) {
        let dialog = ConvertFromDocxDialog::new(
            Arc::new(PdfModel::new()),
            Arc::new(PdfController::new(Arc::new(PdfModel::new()))),
            Arc::new(self.view.clone())
        );
        let view_clone = self.view.clone();

        dialog.run(move |source, output| {
            // This would need a different controller method for ToPdf conversions
            view_clone.show_toast(&format!("DOCX to PDF: {} -> {}", source.display(), output.display()));
        });
    }

    #[cfg(feature = "pptx")]
    /// Handle PDF convert from PPTX
    pub fn handle_pdf_convert_from_pptx(&self) {
        self.view.show_toast("PPTX to PDF conversion - select a PPTX file to convert");
    }

    #[cfg(feature = "xlsx")]
    /// Handle PDF convert from XLSX
    pub fn handle_pdf_convert_from_xlsx(&self) {
        self.view.show_toast("XLSX to PDF conversion - select an XLSX file to convert");
    }

    /// Handle PDF convert from images
    pub fn handle_pdf_convert_from_images(&self) {
        let dialog = ConvertFromImagesDialog::new(
            Arc::new(PdfModel::new()),
            Arc::new(PdfController::new(Arc::new(PdfModel::new()))),
            Arc::new(self.view.clone())
        );
        let view_clone = self.view.clone();

        dialog.run(move |sources, output| {
            view_clone.show_toast(&format!("Images to PDF: {} files -> {}", sources.len(), output.display()));
        });
    }

    /// Show compress PDF dialog
    fn show_pdf_compress_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = CompressPdfDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |quality, output_path, remove_unused, downsample_images, image_dpi| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.compress_pdf(quality, &output_path, remove_unused, downsample_images, image_dpi).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("PDF compressed: {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Compression failed: {}", e));
                    }
                }
            });
        });
    }

    /// Show merge PDFs dialog
    fn show_pdf_merge_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = MergePdfsDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |files, output_path| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.merge_pdfs(&files, &output_path).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("PDFs merged: {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("Merge failed: {}", e));
                    }
                }
            });
        });
    }

    #[cfg(feature = "ocr")]
    /// Handle PDF OCR
    pub fn handle_pdf_ocr(&self) {
        if let Some(page) = self.view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = self.model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<PdfModel>() {
                        self.show_pdf_ocr_dialog(pdf_model.clone());
                    }
                }
            }
        }
    }

    #[cfg(feature = "ocr")]
    /// Show OCR dialog
    fn show_pdf_ocr_dialog(&self, pdf_model: Arc<PdfModel>) {
        let pdf_controller = self.get_pdf_controller_for_model(&pdf_model);
        let dialog = OcrDialog::new(pdf_model, pdf_controller, Arc::new(self.view.clone()));
        let model_clone = self.model.clone();
        let view_clone = self.view.clone();

        dialog.run(move |language, options, output_path| {
            let pdf_controller = Self::get_pdf_controller_for_model_static(&model_clone, &view_clone, &0);
            let controller_clone = pdf_controller.clone();
            glib::spawn_future_local(async move {
                match controller_clone.convert_to(ConversionFormat::Pdf, options).await {
                    Ok(result) => {
                        view_clone.show_toast(&format!("OCR completed: {}", result.output_paths[0].display()));
                    }
                    Err(e) => {
                        view_clone.show_error(&format!("OCR failed: {}", e));
                    }
                }
            });
        });
    }

    /// Helper to get PDF controller for a model (simplified - in real app would track controllers per tab)
    fn get_pdf_controller_for_model(&self, _pdf_model: &Arc<PdfModel>) -> Arc<PdfController> {
        // In a real implementation, we'd track the controller per tab
        // For now, create a new one (this won't have the view connected)
        Arc::new(PdfController::new(Arc::new(PdfModel::new())))
    }

    /// Static helper for callbacks
    fn get_pdf_controller_for_model_static(
        model: &Arc<AppModel>,
        view: &AppView,
        _tab_index: &u32,
    ) -> Arc<PdfController> {
        // Find the PDF tab and get its controller
        if let Some(page) = view.selected_page() {
            if let Some(tab_id) = page.data::<TabId>("tab-id") {
                if let Some(doc) = model.get_document(tab_id) {
                    if let Some(pdf_model) = doc.as_any().downcast_ref::<PdfModel>() {
                        return Arc::new(PdfController::new(pdf_model.clone()));
                    }
                }
            }
        }
        Arc::new(PdfController::new(Arc::new(PdfModel::new())))
    }
}