use crate::modules::pdf::model::{PdfModel, PdfAnnotation, PdfAnnotationType, PdfFormField, PdfFormFieldType};
use crate::modules::pdf::view::PdfView;
use crate::modules::pdf::conversion::{ConversionOptions, ConversionFormat, PageRange, ConverterRegistry};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

/// PDF controller - handles navigation, zoom, annotations, form filling
pub struct PdfController {
    model: Arc<PdfModel>,
    view: Option<Arc<PdfView>>,
    // Annotation creation state
    annotation_tool: Option<PdfAnnotationType>,
    annotation_start: Option<[f64; 2]>,
    // Annotation mode
    annotation_mode: bool,
    // Ink paths for freehand drawing
    ink_paths: Vec<Vec<[f64; 2]>>,
    current_ink_path: Vec<[f64; 2]>,
    // Current annotation style
    annotation_color: [f32; 4],
    annotation_opacity: f32,
    annotation_stroke_width: f32,
}

impl PdfController {
    pub fn new(model: Arc<PdfModel>) -> Self {
        Self {
            model,
            view: None,
            annotation_tool: None,
            annotation_start: None,
            annotation_mode: false,
            ink_paths: Vec::new(),
            current_ink_path: Vec::new(),
            annotation_color: [1.0, 1.0, 0.0, 1.0], // Yellow default
            annotation_opacity: 0.5,
            annotation_stroke_width: 2.0,
        }
    }

    pub fn set_view(&mut self, view: Arc<PdfView>) {
        self.view = Some(view);
    }

    pub fn model(&self) -> &Arc<PdfModel> {
        &self.model
    }

    pub fn view(&self) -> Option<&Arc<PdfView>> {
        self.view.as_ref()
    }

    /// Toggle annotation mode
    pub fn toggle_annotation_mode(&mut self) {
        self.annotation_mode = !self.annotation_mode;
        if let Some(view) = &self.view {
            view.set_annotation_mode(self.annotation_mode);
            if !self.annotation_mode {
                self.set_annotation_tool(None);
            }
        }
    }

    /// Set annotation mode explicitly
    pub fn set_annotation_mode(&mut self, enabled: bool) {
        self.annotation_mode = enabled;
        if let Some(view) = &self.view {
            view.set_annotation_mode(enabled);
            if !enabled {
                self.set_annotation_tool(None);
            }
        }
    }

    /// Set annotation color
    pub fn set_annotation_color(&mut self, color: [f32; 4]) {
        self.annotation_color = color;
    }

    /// Set annotation opacity
    pub fn set_annotation_opacity(&mut self, opacity: f32) {
        self.annotation_opacity = opacity.clamp(0.0, 1.0);
    }

    /// Set annotation stroke width
    pub fn set_annotation_stroke_width(&mut self, width: f32) {
        self.annotation_stroke_width = width.max(0.5);
    }

    /// Load PDF file into view
    pub fn load_file(&self, path: &std::path::Path) {
        if let Some(view) = &self.view {
            view.load_pdf(path);
        }
    }

    /// Go to specific page
    pub fn go_to_page(&self, page: u32) {
        self.model.set_current_page(page);
        if let Some(view) = &self.view {
            view.go_to_page_js(page);
            view.update_page_display(page, self.model.total_pages());
        }
    }

    /// Next page
    pub fn next_page(&self) {
        let current = self.model.current_page();
        let total = self.model.total_pages();
        if current + 1 < total {
            self.go_to_page(current + 1);
        }
    }

    /// Previous page
    pub fn prev_page(&self) {
        let current = self.model.current_page();
        if current > 0 {
            self.go_to_page(current - 1);
        }
    }

    /// First page
    pub fn first_page(&self) {
        self.go_to_page(0);
    }

    /// Last page
    pub fn last_page(&self) {
        let total = self.model.total_pages();
        if total > 0 {
            self.go_to_page(total - 1);
        }
    }

    /// Zoom in
    pub fn zoom_in(&self) {
        self.model.zoom_in();
        self.update_zoom();
    }

    /// Zoom out
    pub fn zoom_out(&self) {
        self.model.zoom_out();
        self.update_zoom();
    }

    /// Reset zoom
    pub fn zoom_reset(&self) {
        self.model.set_zoom(1.0);
        self.update_zoom();
    }

    /// Set specific zoom level
    pub fn set_zoom(&self, zoom: f64) {
        self.model.set_zoom(zoom);
        self.update_zoom();
    }

    /// Zoom to fit page
    pub fn zoom_fit(&self) {
        self.model.zoom_fit_page();
        self.update_zoom();
    }

    /// Zoom to width
    pub fn zoom_width(&self) {
        self.model.zoom_fit_width();
        self.update_zoom();
    }

    fn update_zoom(&self) {
        let zoom = self.model.zoom();
        if let Some(view) = &self.view {
            view.set_zoom_js(zoom);
            view.update_zoom_display(zoom);
        }
    }

    /// Rotate clockwise
    pub fn rotate_clockwise(&self) {
        self.model.rotate_clockwise();
        if let Some(view) = &self.view {
            view.set_rotation_js(self.model.rotation());
        }
    }

    /// Rotate counter-clockwise
    pub fn rotate_counter_clockwise(&self) {
        let current = self.model.rotation();
        self.model.set_rotation(current - 90);
        if let Some(view) = &self.view {
            view.set_rotation_js(self.model.rotation());
        }
    }

    /// Called when PDF finishes loading in WebView
    pub fn on_pdf_loaded(&self, web_view: &webkit2gtk::WebView) {
        // Inject script to get page count and set up communication
        let script = r#"
            // Wait for PDF.js to initialize
            if (window.PDFViewerApplication) {
                window.PDFViewerApplication.eventBus.on('pagesloaded', function(e) {
                    window.chrome.webview.postMessage({
                        type: 'pagesLoaded',
                        totalPages: window.PDFViewerApplication.pagesCount
                    });
                });
                window.PDFViewerApplication.eventBus.on('pagechanging', function(e) {
                    window.chrome.webview.postMessage({
                        type: 'pageChanged',
                        pageNumber: e.pageNumber
                    });
                });
                // Listen for annotation events
                window.PDFViewerApplication.eventBus.on('annotationadded', function(e) {
                    window.chrome.webview.postMessage({
                        type: 'annotationAdded',
                        annotation: e.annotation
                    });
                });
                window.PDFViewerApplication.eventBus.on('annotationchanged', function(e) {
                    window.chrome.webview.postMessage({
                        type: 'annotationChanged',
                        annotation: e.annotation
                    });
                });
                window.PDFViewerApplication.eventBus.on('annotationdeleted', function(e) {
                    window.chrome.webview.postMessage({
                        type: 'annotationDeleted',
                        annotationId: e.annotation.id
                    });
                });
                // Form field changes
                window.PDFViewerApplication.eventBus.on('formfieldchanged', function(e) {
                    window.chrome.webview.postMessage({
                        type: 'formFieldChanged',
                        fieldName: e.field.name,
                        fieldValue: e.field.value
                    });
                });
                // Send initial page count
                if (window.PDFViewerApplication.pagesCount) {
                    window.chrome.webview.postMessage({
                        type: 'pagesLoaded',
                        totalPages: window.PDFViewerApplication.pagesCount
                    });
                }
            }
        "#;
        web_view.evaluate_javascript(script, None, None, None, None);
    }

    /// Handle messages from PDF.js (via WebExtension or user script)
    pub fn handle_message(&self, message: &str) {
        // Parse JSON message from PDF.js
        if let Ok(msg) = serde_json::from_str::<serde_json::Value>(message) {
            if let Some(msg_type) = msg.get("type").and_then(|v| v.as_str()) {
                match msg_type {
                    "pagesLoaded" => {
                        if let Some(total) = msg.get("totalPages").and_then(|v| v.as_u64()) {
                            self.model.set_total_pages(total as u32);
                            if let Some(view) = &self.view {
                                view.update_page_display(self.model.current_page(), total as u32);
                            }
                        }
                    }
                    "pageChanged" => {
                        if let Some(page) = msg.get("pageNumber").and_then(|v| v.as_u64()) {
                            self.model.set_current_page(page as u32);
                            if let Some(view) = &self.view {
                                view.update_page_display(page as u32, self.model.total_pages());
                            }
                        }
                    }
                    "annotationAdded" => {
                        if let Some(annot_data) = msg.get("annotation") {
                            self.handle_annotation_added(annot_data);
                        }
                    }
                    "annotationChanged" => {
                        if let Some(annot_data) = msg.get("annotation") {
                            self.handle_annotation_changed(annot_data);
                        }
                    }
                    "annotationDeleted" => {
                        if let Some(annot_id) = msg.get("annotationId").and_then(|v| v.as_str()) {
                            let page = self.model.current_page();
                            self.model.remove_annotation(page, annot_id);
                        }
                    }
                    "formFieldChanged" => {
                        if let (Some(name), Some(value)) = (
                            msg.get("fieldName").and_then(|v| v.as_str()),
                            msg.get("fieldValue").and_then(|v| v.as_str())
                        ) {
                            self.model.set_form_field_value(name, value.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Handle annotation added from PDF.js
    fn handle_annotation_added(&self, annot_data: &serde_json::Value) {
        // Convert PDF.js annotation to our format and add to model
        // This would extract rect, type, color, etc. from annot_data
    }

    /// Handle annotation changed from PDF.js
    fn handle_annotation_changed(&self, annot_data: &serde_json::Value) {
        // Update annotation in model
    }

    // ==================== Annotation Tools ====================

    /// Set active annotation tool
    pub fn set_annotation_tool(&mut self, tool: Option<PdfAnnotationType>) {
        self.annotation_tool = tool;
        if let Some(view) = &self.view {
            view.set_cursor_for_tool(tool.as_ref());
        }
    }

    /// Get active annotation tool
    pub fn annotation_tool(&self) -> Option<PdfAnnotationType> {
        self.annotation_tool.clone()
    }

    /// Start annotation creation (mouse down)
    pub fn start_annotation(&mut self, page: u32, x: f64, y: f64) {
        if let Some(tool) = self.annotation_tool {
            self.annotation_start = Some([x, y]);

            // For ink tool, start collecting path points
            if tool == PdfAnnotationType::Ink {
                self.current_ink_path.clear();
                self.current_ink_path.push([x, y]);
            }
            // Visual feedback would be shown via view
        }
    }

    /// Update annotation during drag (mouse move)
    pub fn update_annotation(&self, x: f64, y: f64) {
        if let Some(start) = self.annotation_start {
            if let Some(view) = &self.view {
                view.show_annotation_preview(start, [x, y], self.annotation_tool.as_ref());
            }
        }

        // For ink tool, collect path points
        if self.annotation_tool == Some(PdfAnnotationType::Ink) {
            self.current_ink_path.push([x, y]);
        }
    }

    /// Finish annotation creation (mouse up)
    pub fn finish_annotation(&mut self, page: u32, x: f64, y: f64) {
        if let (Some(tool), Some(start)) = (self.annotation_tool.take(), self.annotation_start.take()) {
            match tool {
                PdfAnnotationType::Ink => {
                    // Finalize ink path
                    self.current_ink_path.push([x, y]);
                    if self.current_ink_path.len() > 2 {
                        self.ink_paths.push(self.current_ink_path.clone());
                        self.add_ink(page, self.ink_paths.clone(),
                            [self.annotation_color[0] as f64, self.annotation_color[1] as f64,
                             self.annotation_color[2] as f64, self.annotation_opacity as f64]);
                    }
                    self.current_ink_path.clear();
                }
                PdfAnnotationType::PolyLine | PdfAnnotationType::Polygon => {
                    // For polygons/polylines, add vertex
                    // Implementation would add vertices to a temporary shape
                    let rect = [
                        start[0].min(x),
                        start[1].min(y),
                        (start[0] - x).abs(),
                        (start[1] - y).abs(),
                    ];
                    self.create_standard_annotation(page, tool, rect);
                }
                _ => {
                    let rect = [
                        start[0].min(x),
                        start[1].min(y),
                        (start[0] - x).abs(),
                        (start[1] - y).abs(),
                    ];
                    self.create_standard_annotation(page, tool, rect);
                }
            }

            if let Some(view) = &self.view {
                view.hide_annotation_preview();
            }
        }
    }

    /// Cancel annotation creation
    pub fn cancel_annotation(&mut self) {
        self.annotation_tool = None;
        self.annotation_start = None;
        self.current_ink_path.clear();
        if let Some(view) = &self.view {
            view.hide_annotation_preview();
            view.set_cursor_for_tool(None);
        }
    }

    fn create_standard_annotation(&self, page: u32, tool: PdfAnnotationType, rect: [f64; 4]) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: tool,
            rect,
            color: [
                self.annotation_color[0] as f64,
                self.annotation_color[1] as f64,
                self.annotation_color[2] as f64,
                self.annotation_opacity as f64
            ],
            content: String::new(),
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };

        self.model.add_annotation(annotation.clone());

        // Also add to PDF.js viewer
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    // ==================== Specific Annotation Types ====================

    /// Add highlight annotation
    pub fn add_highlight(&self, page: u32, rect: [f64; 4], color: [f64; 4]) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::Highlight,
            rect,
            color,
            content: String::new(),
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    /// Add underline annotation
    pub fn add_underline(&self, page: u32, rect: [f64; 4], color: [f64; 4]) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::Underline,
            rect,
            color,
            content: String::new(),
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    /// Add strikeout annotation
    pub fn add_strikeout(&self, page: u32, rect: [f64; 4], color: [f64; 4]) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::StrikeOut,
            rect,
            color,
            content: String::new(),
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    /// Add text annotation (sticky note)
    pub fn add_text_annotation(&self, page: u32, x: f64, y: f64, content: String) {
        let rect = [x, y, 20.0, 20.0]; // Small rect for note icon
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::Text,
            rect,
            color: [1.0, 1.0, 0.0, 1.0],
            content,
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    /// Add free text annotation
    pub fn add_free_text(&self, page: u32, rect: [f64; 4], content: String) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::FreeText,
            rect,
            color: [0.0, 0.0, 0.0, 1.0],
            content,
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    /// Add ink annotation (freehand drawing)
    pub fn add_ink(&self, page: u32, paths: Vec<Vec<[f64; 2]>>, color: [f64; 4]) {
        // Convert paths to rect bounds
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for path in &paths {
            for point in path {
                min_x = min_x.min(point[0]);
                min_y = min_y.min(point[1]);
                max_x = max_x.max(point[0]);
                max_y = max_y.max(point[1]);
            }
        }

        let rect = [min_x, min_y, max_x - min_x, max_y - min_y];

        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::Ink,
            rect,
            color,
            content: serde_json::to_string(&paths).unwrap_or_default(),
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_ink_annotation_js(&annotation, &paths);
        }
    }

    /// Add shape annotation (rectangle, ellipse, line, arrow)
    pub fn add_shape(&self, page: u32, shape_type: PdfAnnotationType, rect: [f64; 4], color: [f64; 4], stroke_width: f64) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: shape_type,
            rect,
            color,
            content: stroke_width.to_string(),
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_annotation_js(&annotation);
        }
    }

    /// Add link annotation
    pub fn add_link(&self, page: u32, rect: [f64; 4], url: String) {
        let annotation = PdfAnnotation {
            id: Uuid::new_v4().to_string(),
            page,
            annotation_type: PdfAnnotationType::Link,
            rect,
            color: [0.0, 0.0, 1.0, 1.0],
            content: url,
            author: "User".to_string(),
            created: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            modified: 0,
        };
        self.model.add_annotation(annotation);
        if let Some(view) = &self.view {
            view.add_link_annotation_js(&annotation);
        }
    }

    /// Remove annotation
    pub fn remove_annotation(&self, page: u32, annotation_id: &str) {
        if self.model.remove_annotation(page, annotation_id) {
            if let Some(view) = &self.view {
                view.remove_annotation_js(annotation_id);
            }
        }
    }

    /// Get annotations for current page
    pub fn get_annotations(&self, page: u32) -> Vec<PdfAnnotation> {
        self.model.annotations(page)
    }

    // ==================== Form Filling ====================

    /// Get all form fields
    pub fn get_form_fields(&self) -> Vec<PdfFormField> {
        self.model.form_fields()
    }

    /// Get form fields for specific page
    pub fn get_form_fields_for_page(&self, page: u32) -> Vec<PdfFormField> {
        self.model.form_fields()
            .into_iter()
            .filter(|f| f.page == page)
            .collect()
    }

    /// Set form field value
    pub fn set_form_field_value(&self, field_id: &str, value: String) -> bool {
        self.model.set_form_field_value(field_id, value)
    }

    /// Fill form field at position (for click-to-fill)
    pub fn fill_form_field_at(&self, page: u32, x: f64, y: f64, value: String) -> bool {
        let fields = self.get_form_fields_for_page(page);
        for field in fields {
            if x >= field.rect[0] && x <= field.rect[0] + field.rect[2] &&
               y >= field.rect[1] && y <= field.rect[1] + field.rect[3] {
                return self.set_form_field_value(&field.id, value);
            }
        }
        false
    }

    /// Export form data as FDF/XFDF
    pub fn export_form_data(&self) -> Result<String, anyhow::Error> {
        let fields = self.model.form_fields();
        let mut fdf = String::from("%FDF-1.2\n1 0 obj\n<<\n/FDF << /Fields [\n");

        for field in fields {
            fdf.push_str(&format!(
                "<< /T ({}) /V ({}) >>\n",
                field.name, field.value
            ));
        }

        fdf.push_str("] >>\n>>\nendobj\ntrailer\n<<\n/Root 1 0 R\n>>\n%%EOF\n");
        Ok(fdf)
    }

    /// Import form data from FDF
    pub fn import_form_data(&self, fdf_data: &str) -> Result<(), anyhow::Error> {
        // Simple FDF parsing - would use a proper parser in production
        for line in fdf_data.lines() {
            if line.contains("/T (") && line.contains("/V (") {
                // Extract field name and value
                // This is simplified
            }
        }
        Ok(())
    }

    // ==================== Save Operations ====================

    /// Save PDF with annotations (incremental save)
    pub fn save(&self) -> Result<(), anyhow::Error> {
        self.model.save_incremental()
    }

    /// Save PDF as new file with annotations
    pub fn save_as(&self, path: &PathBuf) -> Result<(), anyhow::Error> {
        self.model.save_as_with_annotations(path)
    }

    /// Sync form fields to PDF before save
    pub fn sync_form_fields(&self) -> Result<(), anyhow::Error> {
        self.model.sync_form_fields_to_pdfium()
    }

    // ==================== PDF.js Communication ====================

    /// Send annotations to PDF.js viewer
    pub fn send_annotations_to_view(&self) {
        if let Some(view) = &self.view {
            let annotations = self.model.annotations(self.model.current_page());
            for annot in annotations {
                view.add_annotation_js(&annot);
            }
        }
    }

    /// Request PDF.js to show/hide annotation toolbar
    pub fn set_annotation_toolbar_visible(&self, visible: bool) {
        if let Some(view) = &self.view {
            view.set_annotation_toolbar_visible(visible);
        }
    }

    // ==================== Page Reorganization ====================

    /// Reorder pages
    pub fn reorder_pages(&mut self, new_order: Vec<u32>) -> Result<(), anyhow::Error> {
        let mut model = self.model.as_ref().clone();
        // Need mutable access to model internals
        // Since PdfModel uses RwLock, we can call the method directly
        // This requires PdfModel to have a mutable method - we'll use the Arc directly
        let model_ref = Arc::get_mut(&mut self.model)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable reference to model"))?;
        model_ref.reorder_pages(new_order)?;

        // Refresh view
        if let Some(view) = &self.view {
            view.update_page_display(model_ref.current_page(), model_ref.total_pages());
            view.web_view().evaluate_javascript(
                &format!("PDFViewerApplication.pdfDocument.numPages = {};", model_ref.total_pages()),
                None, None, None, None
            );
        }
        Ok(())
    }

    /// Move a single page
    pub fn move_page(&mut self, from: u32, to: u32) -> Result<(), anyhow::Error> {
        let model_ref = Arc::get_mut(&mut self.model)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable reference to model"))?;
        model_ref.move_page(from, to)?;

        if let Some(view) = &self.view {
            view.update_page_display(model_ref.current_page(), model_ref.total_pages());
        }
        Ok(())
    }

    /// Delete pages
    pub fn delete_pages(&mut self, indices: &[u32]) -> Result<(), anyhow::Error> {
        let model_ref = Arc::get_mut(&mut self.model)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable reference to model"))?;
        model_ref.delete_pages(indices)?;

        if let Some(view) = &self.view {
            view.update_page_display(model_ref.current_page(), model_ref.total_pages());
        }
        Ok(())
    }

    /// Rotate specific pages
    pub fn rotate_pages(&mut self, indices: &[u32], rotation: i32) -> Result<(), anyhow::Error> {
        let model_ref = Arc::get_mut(&mut self.model)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable reference to model"))?;
        model_ref.rotate_pages(indices, rotation)?;
        Ok(())
    }

    /// Insert blank page
    pub fn insert_blank_page(&mut self, at: u32) -> Result<(), anyhow::Error> {
        let model_ref = Arc::get_mut(&mut self.model)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable reference to model"))?;
        model_ref.insert_blank_page(at)?;

        if let Some(view) = &self.view {
            view.update_page_display(model_ref.current_page(), model_ref.total_pages());
        }
        Ok(())
    }

    /// Extract pages to new PDF
    pub fn extract_pages(&self, indices: &[u32], output_path: &PathBuf) -> Result<(), anyhow::Error> {
        self.model.extract_pages(indices, output_path)
    }

    /// Split PDF
    pub fn split_pdf(&self, ranges: &[(u32, u32)], output_dir: &PathBuf) -> Result<Vec<PathBuf>, anyhow::Error> {
        self.model.split_pdf(ranges, output_dir)
    }

    // ==================== Document Conversion ====================

    /// Get the converter registry
    pub fn converter_registry() -> ConverterRegistry {
        ConverterRegistry::default()
    }

    /// Get available converters for a direction
    pub fn available_converters(direction: crate::modules::pdf::conversion::ConversionDirection) -> Vec<&'static dyn crate::modules::pdf::conversion::DocumentConverter> {
        let registry = Self::converter_registry();
        registry.available_for_direction(direction)
    }

    /// Convert PDF to another format
    pub async fn convert_to(
        &self,
        format: ConversionFormat,
        options: ConversionOptions,
    ) -> Result<crate::modules::pdf::conversion::ConversionResult> {
        let registry = Self::converter_registry();
        let converter = registry.get(&format!("pdf_to_{}", format_str(format)))
            .ok_or_else(|| anyhow::anyhow!("No converter available for format: {:?}", format))?;

        if !converter.is_available() {
            return Err(anyhow::anyhow!("Converter not available (missing dependencies): {:?}", converter.dependencies()));
        }

        converter.convert(self.model.as_ref(), &options).await
    }

    /// Convert from another format to PDF (static method)
    pub async fn convert_from(
        format: ConversionFormat,
        source_path: &PathBuf,
        options: ConversionOptions,
    ) -> Result<crate::modules::pdf::conversion::ConversionResult> {
        let registry = Self::converter_registry();
        let converter = registry.get(&format!("{}_to_pdf", format_str(format)))
            .ok_or_else(|| anyhow::anyhow!("No converter available for format: {:?}", format))?;

        if !converter.is_available() {
            return Err(anyhow::anyhow!("Converter not available (missing dependencies): {:?}", converter.dependencies()));
        }

        // For ToPdf converters, we'd need to load the source document first
        // This is a simplified version - real implementation would load the source
        Err(anyhow::anyhow!("Convert from format not yet fully implemented"))
    }

    /// Compress PDF with various optimization options
    pub async fn compress_pdf(
        &self,
        quality: u8,
        output_path: &PathBuf,
        remove_unused: bool,
        downsample_images: bool,
        image_dpi: u32,
    ) -> Result<crate::modules::pdf::conversion::ConversionResult> {
        let start = std::time::Instant::now();

        let doc_guard = self.model.pdfium_doc.read();
        let doc = doc_guard.as_ref().context("PDF not loaded in pdfium")?;

        // Save with compression options
        // pdfium doesn't have direct compression API, so we save and potentially re-process
        doc.save(output_path, pdfium_render::prelude::PdfSaveFlags::default())?;

        let size = std::fs::metadata(output_path)?.len();

        // TODO: Implement actual compression:
        // - If downsample_images: render pages at lower DPI and re-embed
        // - If remove_unused: use pdfium's object stream compression
        // - Apply quality settings for JPEG images

        Ok(crate::modules::pdf::conversion::ConversionResult {
            output_paths: vec![output_path.clone()],
            metadata: crate::modules::pdf::conversion::ConversionMetadata {
                source_format: "PDF".to_string(),
                target_format: "PDF".to_string(),
                pages_processed: self.model.total_pages(),
                duration_ms: start.elapsed().as_millis() as u64,
                output_size_bytes: size,
            },
            warnings: vec!["Full compression not yet implemented - saved without optimization".to_string()],
        })
    }

    /// Merge multiple PDFs into one
    pub async fn merge_pdfs(
        &self,
        additional_files: &[PathBuf],
        output_path: &PathBuf,
    ) -> Result<crate::modules::pdf::conversion::ConversionResult> {
        let start = std::time::Instant::now();

        let pdfium_lib = self.model.pdfium_lib.read();
        let lib = pdfium_lib.as_ref().context("pdfium not initialized")?.clone();
        drop(pdfium_lib);

        // Create new document for merged result
        let merged_doc = lib.create_new_document()?;

        // First, add pages from current document
        let doc_guard = self.model.pdfium_doc.read();
        let current_doc = doc_guard.as_ref().context("Current PDF not loaded")?;

        for page_idx in 0..current_doc.pages().len() {
            let page = current_doc.pages().get(page_idx);
            if let Some(page) = page {
                // Import page into new document
                merged_doc.pages().insert(page_idx, &page)?;
            }
        }

        let mut current_page_count = current_doc.pages().len();

        // Add pages from additional files
        for file_path in additional_files {
            let ext_doc = lib.load_pdf_from_file(file_path, None)?;
            for page_idx in 0..ext_doc.pages().len() {
                let page = ext_doc.pages().get(page_idx);
                if let Some(page) = page {
                    merged_doc.pages().insert(current_page_count, &page)?;
                    current_page_count += 1;
                }
            }
        }

        // Save merged document
        merged_doc.save(output_path, pdfium_render::prelude::PdfSaveFlags::default())?;

        let size = std::fs::metadata(output_path)?.len();

        Ok(crate::modules::pdf::conversion::ConversionResult {
            output_paths: vec![output_path.clone()],
            metadata: crate::modules::pdf::conversion::ConversionMetadata {
                source_format: "PDF".to_string(),
                target_format: "PDF".to_string(),
                pages_processed: current_page_count as u32,
                duration_ms: start.elapsed().as_millis() as u64,
                output_size_bytes: size,
            },
            warnings: Vec::new(),
        })
    }
}

/// Helper to convert format to string for converter IDs
fn format_str(format: ConversionFormat) -> &'static str {
    match format {
        ConversionFormat::Docx => "docx",
        ConversionFormat::Odp => "odp",
        ConversionFormat::Ods => "ods",
        ConversionFormat::Pptx => "pptx",
        ConversionFormat::Xlsx => "xlsx",
        ConversionFormat::Txt => "text",
        ConversionFormat::Rtf => "rtf",
        ConversionFormat::Html => "html",
        ConversionFormat::Md => "md",
        ConversionFormat::Png => "image",
        ConversionFormat::Jpeg => "image",
        ConversionFormat::Tiff => "image",
        ConversionFormat::Bmp => "image",
        ConversionFormat::Webp => "image",
        ConversionFormat::Xml => "xml",
        ConversionFormat::Json => "json",
        ConversionFormat::Pdf => "ocr", // Special case: OCR converter
    }
}

/// Properties for updating annotations
#[derive(Debug, Clone, Default)]
pub struct PdfAnnotationProperties {
    pub color: Option<[f32; 4]>,
    pub opacity: Option<f32>,
    pub content: Option<String>,
    pub border_width: Option<f32>,
    pub border_style: Option<String>,
}