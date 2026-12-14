use crate::modules::pdf::controller::PdfController;
use crate::modules::pdf::model::{PdfAnnotation, PdfAnnotationType};
use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Orientation, ScrolledWindow, Toolbar, ToolButton, Separator, Label, Entry,
    Button, Popover, ToggleButton, ComboBoxText, SpinButton, Adjustment
};
use webkit2gtk::{WebView, WebContext, Settings, UserContentManager, UserScript, UserScriptInjectionTime};
use std::sync::Arc;
use base64::{Engine as _, engine::general_purpose};

/// PDF view - WebKit-based PDF viewer with toolbar and annotation support
pub struct PdfView {
    container: GtkBox,
    web_view: WebView,
    controller: Option<Arc<PdfController>>,
    // Toolbar widgets
    page_entry: Entry,
    page_label: Label,
    zoom_label: Label,
    // Annotation toolbar
    annotation_toolbar: Option<Toolbar>,
    // Current annotation tool state
    active_tool_button: Option<ToolButton>,
}

impl PdfView {
    pub fn new(controller: Arc<PdfController>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("pdf-view");

        // Main toolbar
        let toolbar = Self::create_main_toolbar();
        container.append(&toolbar);

        // Annotation toolbar (initially hidden)
        let annotation_toolbar = Self::create_annotation_toolbar();
        annotation_toolbar.set_visible(false);
        container.append(&annotation_toolbar);

        // WebView for PDF rendering
        let web_context = WebContext::default().expect("Failed to get WebContext");
        let web_view = WebView::new_with_context(&web_context);

        // Configure WebView for PDF
        let settings = Settings::new();
        settings.set_enable_javascript(true);
        settings.set_enable_plugins(true);
        settings.set_allow_file_access_from_file_urls(true);
        settings.set_allow_universal_access_from_file_urls(true);
        settings.set_javascript_can_access_clipboard(true);
        web_view.set_settings(&settings);

        // Enable PDF.js viewer (built into WebKitGTK)
        web_view.set_is_muted(true);

        // Add user script for annotation communication
        let user_content = UserContentManager::default();
        let script = UserScript::new(
            r#"
                // Annotation communication bridge
                window.pdfAnnotations = {
                    annotations: [],
                    addAnnotation: function(annot) {
                        this.annotations.push(annot);
                        if (window.PDFViewerApplication && window.PDFViewerApplication.annotationLayer) {
                            // Trigger PDF.js to render annotation
                            window.PDFViewerApplication.annotationLayer.render(window.PDFViewerApplication.page - 1);
                        }
                    },
                    removeAnnotation: function(id) {
                        this.annotations = this.annotations.filter(a => a.id !== id);
                    },
                    getAnnotations: function(page) {
                        return this.annotations.filter(a => a.page === page);
                    }
                };
            "#,
            vec!["*".into()],
            UserScriptInjectionTime::Start,
            None,
        );
        user_content.add_script(&script);
        // Note: WebView doesn't directly expose set_user_content_manager in this version
        // Would need to configure via WebContext

        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&web_view));
        container.append(&scrolled);

        // Get toolbar widgets for updates
        let page_entry = toolbar
            .first_child()
            .and_then(|w| w.next_sibling())
            .and_then(|w| w.next_sibling())
            .and_then(|w| w.next_sibling())
            .and_then(|w| w.downcast_ref::<Entry>().cloned())
            .unwrap_or_else(|| Entry::new());

        let page_label = toolbar
            .last_child()
            .and_then(|w| w.prev_sibling())
            .and_then(|w| w.prev_sibling())
            .and_then(|w| w.downcast_ref::<Label>().cloned())
            .unwrap_or_else(|| Label::new(""));

        let zoom_label = toolbar
            .last_child()
            .and_then(|w| w.prev_sibling())
            .and_then(|w| w.prev_sibling())
            .and_then(|w| w.downcast_ref::<Label>().cloned())
            .unwrap_or_else(|| Label::new(""));

        let view = Self {
            container,
            web_view,
            controller: Some(controller),
            page_entry,
            page_label,
            zoom_label,
            annotation_toolbar: Some(annotation_toolbar),
            active_tool_button: None,
        };

        view.connect_signals();
        view
    }

    fn create_main_toolbar() -> Toolbar {
        let toolbar = Toolbar::new();
        toolbar.add_css_class("pdf-toolbar");

        // Navigation
        let first_btn = ToolButton::new(Some("go-first-symbolic"));
        first_btn.set_tooltip_text(Some("First Page (Home)"));
        toolbar.append(&first_btn);

        let prev_btn = ToolButton::new(Some("go-previous-symbolic"));
        prev_btn.set_tooltip_text(Some("Previous Page (Left Arrow)"));
        toolbar.append(&prev_btn);

        let next_btn = ToolButton::new(Some("go-next-symbolic"));
        next_btn.set_tooltip_text(Some("Next Page (Right Arrow)"));
        toolbar.append(&next_btn);

        let last_btn = ToolButton::new(Some("go-last-symbolic"));
        last_btn.set_tooltip_text(Some("Last Page (End)"));
        toolbar.append(&last_btn);

        toolbar.append(&Separator::new());

        // Page entry
        let page_entry = Entry::new();
        page_entry.set_width_chars(6);
        page_entry.set_placeholder_text(Some("Page"));
        page_entry.add_css_class("page-entry");
        let page_entry_item = gtk4::ToolItem::new();
        page_entry_item.set_child(Some(&page_entry));
        toolbar.append(&page_entry_item);

        let page_label = Label::new(Some(" / 0"));
        let page_label_item = gtk4::ToolItem::new();
        page_label_item.set_child(Some(&page_label));
        toolbar.append(&page_label_item);

        toolbar.append(&Separator::new());

        // Zoom controls
        let zoom_out_btn = ToolButton::new(Some("zoom-out-symbolic"));
        zoom_out_btn.set_tooltip_text(Some("Zoom Out (Ctrl+-)"));
        toolbar.append(&zoom_out_btn);

        let zoom_combo = ComboBoxText::new();
        for zoom in &["50%", "75%", "100%", "125%", "150%", "200%", "Fit Page", "Fit Width"] {
            zoom_combo.append_text(zoom);
        }
        zoom_combo.set_active_id(Some("2")); // 100%
        zoom_combo.set_width_chars(10);
        let zoom_combo_item = gtk4::ToolItem::new();
        zoom_combo_item.set_child(Some(&zoom_combo));
        toolbar.append(&zoom_combo_item);

        let zoom_in_btn = ToolButton::new(Some("zoom-in-symbolic"));
        zoom_in_btn.set_tooltip_text(Some("Zoom In (Ctrl+=)"));
        toolbar.append(&zoom_in_btn);

        let zoom_reset_btn = ToolButton::new(Some("zoom-original-symbolic"));
        zoom_reset_btn.set_tooltip_text(Some("Reset Zoom (Ctrl+0)"));
        toolbar.append(&zoom_reset_btn);

        let zoom_fit_btn = ToolButton::new(Some("zoom-fit-best-symbolic"));
        zoom_fit_btn.set_tooltip_text(Some("Fit Page"));
        toolbar.append(&zoom_fit_btn);

        toolbar.append(&Separator::new());

        // Rotation
        let rotate_left = ToolButton::new(Some("object-rotate-left-symbolic"));
        rotate_left.set_tooltip_text(Some("Rotate Left (Ctrl+Shift+Left)"));
        toolbar.append(&rotate_left);

        let rotate_right = ToolButton::new(Some("object-rotate-right-symbolic"));
        rotate_right.set_tooltip_text(Some("Rotate Right (Ctrl+Shift+Right)"));
        toolbar.append(&rotate_right);

        toolbar.append(&Separator::new());

        // Annotation mode toggle
        let annotate_mode = ToggleButton::new();
        annotate_mode.set_icon_name("accessories-text-editor-symbolic");
        annotate_mode.set_tooltip_text(Some("Annotation Mode (A)"));
        annotate_mode.add_css_class("annotate-toggle");
        let annotate_item = gtk4::ToolItem::new();
        annotate_item.set_child(Some(&annotate_mode));
        toolbar.append(&annotate_item);

        // Save
        let save_btn = ToolButton::new(Some("document-save-symbolic"));
        save_btn.set_tooltip_text(Some("Save (Ctrl+S)"));
        toolbar.append(&save_btn);

        // Connect toolbar signals (will be connected in connect_signals)
        toolbar
    }

    fn create_annotation_toolbar() -> Toolbar {
        let toolbar = Toolbar::new();
        toolbar.add_css_class("annotation-toolbar");
        toolbar.add_css_class("hidden");

        // Selection tool
        let select_btn = ToolButton::new(Some("mouse-symbolic"));
        select_btn.set_tooltip_text(Some("Select (V)"));
        toolbar.append(&select_btn);

        toolbar.append(&Separator::new());

        // Highlight
        let highlight_btn = ToolButton::new(Some("text-highlight-symbolic"));
        highlight_btn.set_tooltip_text(Some("Highlight Text (H)"));
        toolbar.append(&highlight_btn);

        // Underline
        let underline_btn = ToolButton::new(Some("format-underline-symbolic"));
        underline_btn.set_tooltip_text(Some("Underline (U)"));
        toolbar.append(&underline_btn);

        // Strikeout
        let strikeout_btn = ToolButton::new(Some("format-strikethrough-symbolic"));
        strikeout_btn.set_tooltip_text(Some("Strikeout"));
        toolbar.append(&strikeout_btn);

        toolbar.append(&Separator::new());

        // Text annotation
        let text_annot_btn = ToolButton::new(Some("accessories-text-editor-symbolic"));
        text_annot_btn.set_tooltip_text(Some("Add Text Note (T)"));
        toolbar.append(&text_annot_btn);

        // Free text
        let free_text_btn = ToolButton::new(Some("format-text-symbolic"));
        free_text_btn.set_tooltip_text(Some("Add Free Text"));
        toolbar.append(&free_text_btn);

        toolbar.append(&Separator::new());

        // Shapes
        let shape_combo = ComboBoxText::new();
        for (name, _) in &[
            ("Rectangle", PdfAnnotationType::Square),
            ("Ellipse", PdfAnnotationType::Circle),
            ("Line", PdfAnnotationType::PolyLine),
            ("Arrow", PdfAnnotationType::PolyLine),
            ("Polygon", PdfAnnotationType::Polygon),
            ("Cloud", PdfAnnotationType::Polygon),
        ] {
            shape_combo.append_text(name);
        }
        shape_combo.set_active_id(Some("0"));
        let shape_item = gtk4::ToolItem::new();
        shape_item.set_child(Some(&shape_combo));
        toolbar.append(&shape_item);

        let draw_shape_btn = ToolButton::new(Some("insert-object-symbolic"));
        draw_shape_btn.set_tooltip_text(Some("Draw Shape"));
        toolbar.append(&draw_shape_btn);

        toolbar.append(&Separator::new());

        // Ink/Freehand
        let ink_btn = ToolButton::new(Some("input-tablet-symbolic"));
        ink_btn.set_tooltip_text(Some("Freehand Drawing (P)"));
        toolbar.append(&ink_btn);

        toolbar.append(&Separator::new());

        // Color picker for annotations
        let color_btn = Button::new();
        color_btn.set_icon_name("color-select-symbolic");
        color_btn.set_tooltip_text(Some("Annotation Color"));
        color_btn.add_css_class("flat");
        let color_item = gtk4::ToolItem::new();
        color_item.set_child(Some(&color_btn));
        toolbar.append(&color_item);

        // Stroke width
        let stroke_spin = SpinButton::new(Some(&Adjustment::new(2.0, 0.5, 20.0, 0.5, 1.0, 0.0)), 0.5, 1);
        stroke_spin.set_width_chars(4);
        stroke_spin.set_tooltip_text(Some("Stroke Width"));
        let stroke_item = gtk4::ToolItem::new();
        stroke_item.set_child(Some(&stroke_spin));
        toolbar.append(&stroke_item);

        toolbar.append(&Separator::new());

        // Close annotation toolbar
        let close_btn = ToolButton::new(Some("window-close-symbolic"));
        close_btn.set_tooltip_text(Some("Close Annotation Tools (Esc)"));
        toolbar.append(&close_btn);

        toolbar
    }

    fn connect_signals(&self) {
        let controller = self.controller.clone().unwrap();
        let web_view = self.web_view.clone();
        let page_entry = self.page_entry.clone();
        let page_label = self.page_label.clone();
        let zoom_label = self.zoom_label.clone();
        let annotation_toolbar = self.annotation_toolbar.clone();

        // Page entry activation
        page_entry.connect_activate(move |entry| {
            if let Ok(page) = entry.text().parse::<u32>() {
                if page > 0 {
                    controller.go_to_page(page - 1);
                }
            }
        });

        // WebView load changed - inject PDF.js viewer
        web_view.connect_load_changed(move |view, event| {
            if event == webkit2gtk::LoadEvent::Finished {
                controller.on_pdf_loaded(view);
            }
        });

        // Keyboard shortcuts
        let key_controller = gtk4::EventControllerKey::new();
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        key_controller.connect_key_pressed(move |_, keyval, keycode, state| {
            view_clone.handle_key_press(keyval, state, &controller_clone)
        });
        self.web_view.add_controller(key_controller);

        // Mouse interaction for annotations
        let click_gesture = gtk4::GestureClick::new();
        click_gesture.set_button(0);
        let controller_clone = controller.clone();
        let web_view_clone = web_view.clone();
        click_gesture.connect_pressed(move |_, n_press, x, y| {
            if n_press == 1 {
                controller_clone.handle_canvas_click(x, y);
            }
        });
        web_view.add_controller(click_gesture);

        // Drag for annotation creation
        let drag_gesture = gtk4::GestureDrag::new();
        drag_gesture.set_button(gdk4::BUTTON_PRIMARY);
        let controller_clone = controller.clone();
        let web_view_clone = web_view.clone();
        drag_gesture.connect_drag_begin(move |_, x, y| {
            controller_clone.handle_drag_begin(x, y);
        });
        let controller_clone = controller.clone();
        drag_gesture.connect_drag_update(move |_, x, y| {
            controller_clone.handle_drag_update(x, y);
        });
        let controller_clone = controller.clone();
        drag_gesture.connect_drag_end(move |_, x, y| {
            controller_clone.handle_drag_end(x, y);
        });
        web_view.add_controller(drag_gesture);
    }

    fn handle_key_press(&self, keyval: u32, state: gdk4::ModifierType, controller: &Arc<PdfController>) -> glib::Propagation {
        let ctrl = state.contains(gdk4::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk4::ModifierType::SHIFT_MASK);

        use gdk4::Key;
        match (keyval, ctrl, shift) {
            // Navigation
            (Key::Left, false, _) => { controller.prev_page(); glib::Propagation::Stop }
            (Key::Right, false, _) => { controller.next_page(); glib::Propagation::Stop }
            (Key::Home, false, _) => { controller.first_page(); glib::Propagation::Stop }
            (Key::End, false, _) => { controller.last_page(); glib::Propagation::Stop }
            (Key::PageUp, false, _) => { controller.prev_page(); glib::Propagation::Stop }
            (Key::PageDown, false, _) => { controller.next_page(); glib::Propagation::Stop }

            // Zoom
            (Key::equal, true, _) => { controller.zoom_in(); glib::Propagation::Stop } // Ctrl+=
            (Key::minus, true, _) => { controller.zoom_out(); glib::Propagation::Stop } // Ctrl+-
            (Key::Key_0, true, _) => { controller.zoom_reset(); glib::Propagation::Stop } // Ctrl+0

            // Rotation
            (Key::Left, true, true) => { controller.rotate_counter_clockwise(); glib::Propagation::Stop } // Ctrl+Shift+Left
            (Key::Right, true, true) => { controller.rotate_clockwise(); glib::Propagation::Stop } // Ctrl+Shift+Right

            // Annotation tools
            (Key::v, false, _) => { controller.set_annotation_tool(None); glib::Propagation::Stop } // Select
            (Key::h, false, _) => { controller.set_annotation_tool(Some(PdfAnnotationType::Highlight)); glib::Propagation::Stop }
            (Key::t, false, _) => { controller.set_annotation_tool(Some(PdfAnnotationType::Text)); glib::Propagation::Stop }
            (Key::p, false, _) => { controller.set_annotation_tool(Some(PdfAnnotationType::Ink)); glib::Propagation::Stop }

            // Escape - cancel annotation / exit annotation mode
            (Key::Escape, false, _) => {
                controller.cancel_annotation();
                if let Some(view) = self.controller.as_ref().and_then(|c| c.view()) {
                    view.set_annotation_mode(false);
                }
                glib::Propagation::Stop
            }

            // Save
            (Key::s, true, _) => {
                let _ = controller.save();
                glib::Propagation::Stop
            }

            _ => glib::Propagation::Proceed,
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    pub fn web_view(&self) -> &WebView {
        &self.web_view
    }

    /// Load a PDF file
    pub fn load_pdf(&self, path: &std::path::Path) {
        let uri = format!("file://{}", path.to_string_lossy());
        self.web_view.load_uri(&uri);
    }

    /// Load PDF from bytes (for unsaved documents)
    pub fn load_pdf_bytes(&self, bytes: &[u8]) {
        let base64 = general_purpose::STANDARD.encode(bytes);
        let uri = format!("data:application/pdf;base64,{}", base64);
        self.web_view.load_uri(&uri);
    }

    /// Update page display
    pub fn update_page_display(&self, current: u32, total: u32) {
        self.page_entry.set_text(&(current + 1).to_string());
        self.page_label.set_text(&format!(" / {}", total));
    }

    /// Update zoom display
    pub fn update_zoom_display(&self, zoom: f64) {
        self.zoom_label.set_text(&format!("{}%", (zoom * 100.0).round() as i32));
    }

    /// Go to specific page (via JavaScript)
    pub fn go_to_page_js(&self, page: u32) {
        let script = format!("PDFViewerApplication.page = {};", page + 1);
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Set zoom via JavaScript
    pub fn set_zoom_js(&self, zoom: f64) {
        let script = format!("PDFViewerApplication.pdfViewer.currentScaleValue = '{}';", zoom);
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Set rotation via JavaScript
    pub fn set_rotation_js(&self, rotation: i32) {
        let script = format!("PDFViewerApplication.pdfViewer.pagesRotation = {};", rotation);
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Show/hide annotation toolbar
    pub fn set_annotation_mode(&self, enabled: bool) {
        if let Some(toolbar) = &self.annotation_toolbar {
            toolbar.set_visible(enabled);
            if enabled {
                toolbar.remove_css_class("hidden");
            } else {
                toolbar.add_css_class("hidden");
            }
        }
    }

    /// Set cursor for annotation tool
    pub fn set_cursor_for_tool(&self, tool: Option<&PdfAnnotationType>) {
        // Would set cursor style on web_view
    }

    /// Show annotation preview during drag
    pub fn show_annotation_preview(&self, start: [f64; 2], end: [f64; 2], tool: Option<&PdfAnnotationType>) {
        // Would inject JavaScript to show preview rectangle
    }

    /// Hide annotation preview
    pub fn hide_annotation_preview(&self) {
        // Would inject JavaScript to hide preview
    }

    /// Add annotation to PDF.js viewer
    pub fn add_annotation_js(&self, annotation: &PdfAnnotation) {
        let script = format!(
            r#"
                if (window.pdfAnnotations) {{
                    window.pdfAnnotations.addAnnotation({{
                        id: "{}",
                        page: {},
                        type: "{}",
                        rect: [{}, {}, {}, {}],
                        color: [{}, {}, {}, {}],
                        content: "{}"
                    }});
                }}
            "#,
            annotation.id,
            annotation.page,
            format!("{:?}", annotation.annotation_type).to_lowercase(),
            annotation.rect[0], annotation.rect[1], annotation.rect[2], annotation.rect[3],
            annotation.color[0], annotation.color[1], annotation.color[2], annotation.color[3],
            annotation.content.replace('"', "\\\"")
        );
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Add ink annotation to PDF.js viewer
    pub fn add_ink_annotation_js(&self, annotation: &PdfAnnotation, paths: &Vec<Vec<[f64; 2]>>) {
        let paths_json = serde_json::to_string(paths).unwrap_or_default();
        let script = format!(
            r#"
                if (window.pdfAnnotations) {{
                    window.pdfAnnotations.addAnnotation({{
                        id: "{}",
                        page: {},
                        type: "ink",
                        rect: [{}, {}, {}, {}],
                        color: [{}, {}, {}, {}],
                        content: "{}",
                        paths: {}
                    }});
                }}
            "#,
            annotation.id,
            annotation.page,
            annotation.rect[0], annotation.rect[1], annotation.rect[2], annotation.rect[3],
            annotation.color[0], annotation.color[1], annotation.color[2], annotation.color[3],
            annotation.content.replace('"', "\\\""),
            paths_json
        );
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Add link annotation to PDF.js viewer
    pub fn add_link_annotation_js(&self, annotation: &PdfAnnotation) {
        let script = format!(
            r#"
                if (window.PDFViewerApplication && window.PDFViewerApplication.linkService) {{
                    // Add link annotation
                    const link = {{
                        id: "{}",
                        url: "{}",
                        rect: [{}, {}, {}, {}]
                    }};
                    window.PDFViewerApplication.linkService.addLink(link);
                }}
            "#,
            annotation.id,
            annotation.content.replace('"', "\\\""),
            annotation.rect[0], annotation.rect[1], annotation.rect[2], annotation.rect[3]
        );
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Remove annotation from PDF.js viewer
    pub fn remove_annotation_js(&self, annotation_id: &str) {
        let script = format!(
            r#"
                if (window.pdfAnnotations) {{
                    window.pdfAnnotations.removeAnnotation("{}");
                }}
            "#,
            annotation_id
        );
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }

    /// Show/hide annotation toolbar in PDF.js
    pub fn set_annotation_toolbar_visible(&self, visible: bool) {
        let script = format!(
            "PDFViewerApplication.toolbar.annotationToolbar.style.display = '{}';",
            if visible { "block" } else { "none" }
        );
        self.web_view.evaluate_javascript(&script, None, None, None, None);
    }
}

impl Clone for PdfView {
    fn clone(&self) -> Self {
        Self {
            container: self.container.clone(),
            web_view: self.web_view.clone(),
            controller: self.controller.clone(),
            page_entry: self.page_entry.clone(),
            page_label: self.page_label.clone(),
            zoom_label: self.zoom_label.clone(),
            annotation_toolbar: self.annotation_toolbar.clone(),
            active_tool_button: self.active_tool_button.clone(),
        }
    }
}