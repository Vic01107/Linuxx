use crate::modules::pdf::controller::PdfController;
use crate::modules::pdf::model::{PdfAnnotation, PdfAnnotationType};
use crate::modules::pdf::conversion::ConversionFormat;
use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Orientation, ScrolledWindow, Toolbar, ToolButton, Separator, Label, Entry,
    Button, Popover, ToggleButton, ComboBoxText, SpinButton, Adjustment, MenuButton, MenuModel,
    gio::Menu
};
use webkit2gtk::{WebView, WebContext, Settings, UserContentManager, UserScript, UserScriptInjectionTime};
use std::sync::Arc;
use base64::{Engine as _, engine::general_purpose};
use glib::clone;

/// PDF view - WebKit-based PDF viewer with toolbar and annotation support
pub struct PdfView {
    container: GtkBox,
    web_view: WebView,
    controller: Option<Arc<PdfController>>,
    // Toolbar widgets
    page_entry: Entry,
    page_label: Label,
    zoom_label: Label,
    zoom_combo: ComboBoxText,
    // Toolbar buttons for signal connection
    first_btn: ToolButton,
    prev_btn: ToolButton,
    next_btn: ToolButton,
    last_btn: ToolButton,
    zoom_out_btn: ToolButton,
    zoom_in_btn: ToolButton,
    zoom_reset_btn: ToolButton,
    zoom_fit_btn: ToolButton,
    rotate_left: ToolButton,
    rotate_right: ToolButton,
    annotate_mode: ToggleButton,
    save_btn: ToolButton,
    // Annotation toolbar
    annotation_toolbar: Option<Toolbar>,
    // Current annotation tool state
    active_tool_button: Option<ToolButton>,
    // Annotation toolbar buttons
    select_btn: ToolButton,
    highlight_btn: ToolButton,
    underline_btn: ToolButton,
    strikeout_btn: ToolButton,
    text_annot_btn: ToolButton,
    free_text_btn: ToolButton,
    draw_shape_btn: ToolButton,
    ink_btn: ToolButton,
    color_btn: Button,
    stroke_spin: SpinButton,
    close_annot_btn: ToolButton,
}

impl PdfView {
    pub fn new(controller: Arc<PdfController>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("pdf-view");

        // Main toolbar - create and get all widgets
        let (toolbar, toolbar_widgets) = Self::create_main_toolbar();
        container.append(&toolbar);

        // Annotation toolbar (initially hidden)
        let (annotation_toolbar, annot_widgets) = Self::create_annotation_toolbar();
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

        let view = Self {
            container,
            web_view,
            controller: Some(controller),
            page_entry: toolbar_widgets.page_entry,
            page_label: toolbar_widgets.page_label,
            zoom_label: toolbar_widgets.zoom_label,
            zoom_combo: toolbar_widgets.zoom_combo,
            first_btn: toolbar_widgets.first_btn,
            prev_btn: toolbar_widgets.prev_btn,
            next_btn: toolbar_widgets.next_btn,
            last_btn: toolbar_widgets.last_btn,
            zoom_out_btn: toolbar_widgets.zoom_out_btn,
            zoom_in_btn: toolbar_widgets.zoom_in_btn,
            zoom_reset_btn: toolbar_widgets.zoom_reset_btn,
            zoom_fit_btn: toolbar_widgets.zoom_fit_btn,
            rotate_left: toolbar_widgets.rotate_left,
            rotate_right: toolbar_widgets.rotate_right,
            annotate_mode: toolbar_widgets.annotate_mode,
            save_btn: toolbar_widgets.save_btn,
            annotation_toolbar: Some(annotation_toolbar),
            active_tool_button: None,
            select_btn: annot_widgets.select_btn,
            highlight_btn: annot_widgets.highlight_btn,
            underline_btn: annot_widgets.underline_btn,
            strikeout_btn: annot_widgets.strikeout_btn,
            text_annot_btn: annot_widgets.text_annot_btn,
            free_text_btn: annot_widgets.free_text_btn,
            draw_shape_btn: annot_widgets.draw_shape_btn,
            ink_btn: annot_widgets.ink_btn,
            color_btn: annot_widgets.color_btn,
            stroke_spin: annot_widgets.stroke_spin,
            close_annot_btn: annot_widgets.close_annot_btn,
        };

        view.connect_signals();
        view
    }

// Struct to hold main toolbar widgets
struct MainToolbarWidgets {
    page_entry: Entry,
    page_label: Label,
    zoom_label: Label,
    zoom_combo: ComboBoxText,
    first_btn: ToolButton,
    prev_btn: ToolButton,
    next_btn: ToolButton,
    last_btn: ToolButton,
    zoom_out_btn: ToolButton,
    zoom_in_btn: ToolButton,
    zoom_reset_btn: ToolButton,
    zoom_fit_btn: ToolButton,
    rotate_left: ToolButton,
    rotate_right: ToolButton,
    annotate_mode: ToggleButton,
    save_btn: ToolButton,
}

    fn create_main_toolbar() -> (Toolbar, MainToolbarWidgets) {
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

        toolbar.append(&Separator::new());

        // Page reorganization menu
        let pages_menu_btn = MenuButton::new();
        pages_menu_btn.set_icon_name("view-pages-symbolic");
        pages_menu_btn.set_tooltip_text(Some("Page Operations"));
        pages_menu_btn.set_menu_model(Some(&Self::create_pages_menu()));
        let pages_menu_item = gtk4::ToolItem::new();
        pages_menu_item.set_child(Some(&pages_menu_btn));
        toolbar.append(&pages_menu_item);

        // Conversion menu
        let convert_menu_btn = MenuButton::new();
        convert_menu_btn.set_icon_name("document-export-symbolic");
        convert_menu_btn.set_tooltip_text(Some("Convert To..."));
        convert_menu_btn.set_menu_model(Some(&Self::create_convert_menu()));
        let convert_menu_item = gtk4::ToolItem::new();
        convert_menu_item.set_child(Some(&convert_menu_btn));
        toolbar.append(&convert_menu_item);

        let widgets = MainToolbarWidgets {
            page_entry,
            page_label,
            zoom_label,
            zoom_combo,
            first_btn,
            prev_btn,
            next_btn,
            last_btn,
            zoom_out_btn,
            zoom_in_btn,
            zoom_reset_btn,
            zoom_fit_btn,
            rotate_left,
            rotate_right,
            annotate_mode,
            save_btn,
        };

        (toolbar, widgets)
    }

    fn create_pages_menu() -> Menu {
        let menu = Menu::new();

        // Reorder pages
        let reorder_item = gio::MenuItem::new(Some("Reorder Pages..."), Some("app.pdf-reorder"));
        menu.append_item(&reorder_item);

        // Move page
        let move_item = gio::MenuItem::new(Some("Move Page..."), Some("app.pdf-move-page"));
        menu.append_item(&move_item);

        // Delete pages
        let delete_item = gio::MenuItem::new(Some("Delete Pages..."), Some("app.pdf-delete-pages"));
        menu.append_item(&delete_item);

        menu.append_section(None, &{
            let section = Menu::new();
            let rotate_item = gio::MenuItem::new(Some("Rotate Pages..."), Some("app.pdf-rotate-pages"));
            section.append_item(&rotate_item);
            let insert_item = gio::MenuItem::new(Some("Insert Blank Page..."), Some("app.pdf-insert-blank"));
            section.append_item(&insert_item);
            section
        });

        menu.append_section(None, &{
            let section = Menu::new();
            let extract_item = gio::MenuItem::new(Some("Extract Pages..."), Some("app.pdf-extract"));
            section.append_item(&extract_item);
            let split_item = gio::MenuItem::new(Some("Split PDF..."), Some("app.pdf-split"));
            section.append_item(&split_item);
            section
        });

        menu
    }

    fn create_convert_menu() -> Menu {
        let menu = Menu::new();

        // Images
        let images_section = Menu::new();
        let to_png = gio::MenuItem::new(Some("To PNG Images..."), Some("app.pdf-convert-to-png"));
        images_section.append_item(&to_png);
        let to_jpeg = gio::MenuItem::new(Some("To JPEG Images..."), Some("app.pdf-convert-to-jpeg"));
        images_section.append_item(&to_jpeg);
        let to_tiff = gio::MenuItem::new(Some("To TIFF Images..."), Some("app.pdf-convert-to-tiff"));
        images_section.append_item(&to_tiff);
        menu.append_section(Some("Images"), &images_section);

        // Documents
        let docs_section = Menu::new();
        let to_txt = gio::MenuItem::new(Some("To Plain Text..."), Some("app.pdf-convert-to-txt"));
        docs_section.append_item(&to_txt);
        let to_json = gio::MenuItem::new(Some("To JSON (Structured)..."), Some("app.pdf-convert-to-json"));
        docs_section.append_item(&to_json);
        #[cfg(feature = "docx")]
        {
            let to_docx = gio::MenuItem::new(Some("To Word (DOCX)..."), Some("app.pdf-convert-to-docx"));
            docs_section.append_item(&to_docx);
        }
        menu.append_section(Some("Documents"), &docs_section);

        // To PDF (from other formats)
        let to_pdf_section = Menu::new();
        #[cfg(feature = "docx")]
        {
            let from_docx = gio::MenuItem::new(Some("From Word (DOCX)..."), Some("app.pdf-convert-from-docx"));
            to_pdf_section.append_item(&from_docx);
        }
        #[cfg(feature = "pptx")]
        {
            let from_pptx = gio::MenuItem::new(Some("From PowerPoint (PPTX)..."), Some("app.pdf-convert-from-pptx"));
            to_pdf_section.append_item(&from_pptx);
        }
        #[cfg(feature = "xlsx")]
        {
            let from_xlsx = gio::MenuItem::new(Some("From Excel (XLSX)..."), Some("app.pdf-convert-from-xlsx"));
            to_pdf_section.append_item(&from_xlsx);
        }
        let from_images = gio::MenuItem::new(Some("From Images..."), Some("app.pdf-convert-from-images"));
        to_pdf_section.append_item(&from_images);
        menu.append_section(Some("To PDF"), &to_pdf_section);

        // OCR
        #[cfg(feature = "ocr")]
        {
            let ocr_section = Menu::new();
            let ocr_item = gio::MenuItem::new(Some("OCR (Make Searchable)..."), Some("app.pdf-ocr"));
            ocr_section.append_item(&ocr_item);
            menu.append_section(Some("OCR"), &ocr_section);
        }

        menu
    }

// Struct to hold annotation toolbar widgets
struct AnnotationToolbarWidgets {
    select_btn: ToolButton,
    highlight_btn: ToolButton,
    underline_btn: ToolButton,
    strikeout_btn: ToolButton,
    text_annot_btn: ToolButton,
    free_text_btn: ToolButton,
    draw_shape_btn: ToolButton,
    ink_btn: ToolButton,
    color_btn: Button,
    stroke_spin: SpinButton,
    close_annot_btn: ToolButton,
}

    fn create_annotation_toolbar() -> (Toolbar, AnnotationToolbarWidgets) {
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
        let close_annot_btn = ToolButton::new(Some("window-close-symbolic"));
        close_annot_btn.set_tooltip_text(Some("Close Annotation Tools (Esc)"));
        toolbar.append(&close_annot_btn);

        let widgets = AnnotationToolbarWidgets {
            select_btn,
            highlight_btn,
            underline_btn,
            strikeout_btn,
            text_annot_btn,
            free_text_btn,
            draw_shape_btn,
            ink_btn,
            color_btn,
            stroke_spin,
            close_annot_btn,
        };

        (toolbar, widgets)
    }

    fn connect_signals(&self) {
        let controller = self.controller.clone().unwrap();
        let web_view = self.web_view.clone();
        let page_entry = self.page_entry.clone();
        let page_label = self.page_label.clone();
        let zoom_label = self.zoom_label.clone();
        let zoom_combo = self.zoom_combo.clone();
        let annotation_toolbar = self.annotation_toolbar.clone();

        // Page entry activation
        page_entry.connect_activate(move |entry| {
            if let Ok(page) = entry.text().parse::<u32>() {
                if page > 0 {
                    controller.go_to_page(page - 1);
                }
            }
        });

        // Navigation buttons
        self.first_btn.connect_clicked(clone!(@strong controller => move |_| controller.first_page()));
        self.prev_btn.connect_clicked(clone!(@strong controller => move |_| controller.prev_page()));
        self.next_btn.connect_clicked(clone!(@strong controller => move |_| controller.next_page()));
        self.last_btn.connect_clicked(clone!(@strong controller => move |_| controller.last_page()));

        // Zoom controls
        self.zoom_out_btn.connect_clicked(clone!(@strong controller => move |_| controller.zoom_out()));
        self.zoom_in_btn.connect_clicked(clone!(@strong controller => move |_| controller.zoom_in()));
        self.zoom_reset_btn.connect_clicked(clone!(@strong controller => move |_| controller.zoom_reset()));
        self.zoom_fit_btn.connect_clicked(clone!(@strong controller => move |_| controller.zoom_fit()));

        // Zoom combo box
        zoom_combo.connect_changed(move |combo| {
            if let Some(text) = combo.active_text() {
                match text.as_str() {
                    "50%" => controller.set_zoom(0.5),
                    "75%" => controller.set_zoom(0.75),
                    "100%" => controller.set_zoom(1.0),
                    "125%" => controller.set_zoom(1.25),
                    "150%" => controller.set_zoom(1.5),
                    "200%" => controller.set_zoom(2.0),
                    "Fit Page" => controller.zoom_fit(),
                    "Fit Width" => controller.zoom_width(),
                    _ => {}
                }
            }
        });

        // Rotation
        self.rotate_left.connect_clicked(clone!(@strong controller => move |_| controller.rotate_counter_clockwise()));
        self.rotate_right.connect_clicked(clone!(@strong controller => move |_| controller.rotate_clockwise()));

        // Annotation mode toggle
        self.annotate_mode.connect_toggled(clone!(@strong controller => move |btn| {
            controller.set_annotation_mode(btn.is_active());
        }));

        // Save button
        self.save_btn.connect_clicked(clone!(@strong controller => move |_| {
            let _ = controller.save();
        }));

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

        // Mouse interaction for annotations - click to place text annotations, etc.
        let click_gesture = gtk4::GestureClick::new();
        click_gesture.set_button(0);
        let controller_clone = controller.clone();
        click_gesture.connect_pressed(move |_, n_press, x, y| {
            if n_press == 1 {
                // Delegate to controller's annotation handling
                if let Some(tool) = controller_clone.annotation_tool() {
                    let page = controller_clone.model.current_page();
                    match tool {
                        PdfAnnotationType::Text => {
                            // Add text annotation at click position
                            controller_clone.add_text_annotation(page, x, y, String::new());
                        }
                        PdfAnnotationType::FreeText => {
                            // Add free text at click position
                            let rect = [x, y, 200.0, 50.0];
                            controller_clone.add_free_text(page, rect, String::new());
                        }
                        _ => {}
                    }
                }
            }
        });
        web_view.add_controller(click_gesture);

        // Drag for annotation creation (ink, shapes)
        let drag_gesture = gtk4::GestureDrag::new();
        drag_gesture.set_button(gdk4::BUTTON_PRIMARY);
        let controller_clone = controller.clone();
        drag_gesture.connect_drag_begin(move |_, x, y| {
            if let Some(tool) = controller_clone.annotation_tool() {
                let page = controller_clone.model.current_page();
                controller_clone.start_annotation(page, x, y);
            }
        });
        let controller_clone = controller.clone();
        drag_gesture.connect_drag_update(move |_, x, y| {
            if controller_clone.annotation_tool().is_some() {
                controller_clone.update_annotation(x, y);
            }
        });
        let controller_clone = controller.clone();
        drag_gesture.connect_drag_end(move |_, x, y| {
            if controller_clone.annotation_tool().is_some() {
                let page = controller_clone.model.current_page();
                controller_clone.finish_annotation(page, x, y);
            }
        });
        web_view.add_controller(drag_gesture);

        // Annotation toolbar buttons
        self.select_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(None)));
        self.highlight_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(Some(PdfAnnotationType::Highlight))));
        self.underline_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(Some(PdfAnnotationType::Underline))));
        self.strikeout_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(Some(PdfAnnotationType::StrikeOut))));
        self.text_annot_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(Some(PdfAnnotationType::Text))));
        self.free_text_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(Some(PdfAnnotationType::FreeText))));
        self.ink_btn.connect_clicked(clone!(@strong controller => move |_| controller.set_annotation_tool(Some(PdfAnnotationType::Ink))));

        // Close annotation toolbar
        self.close_annot_btn.connect_clicked(clone!(@strong controller => move |_| {
            controller.set_annotation_mode(false);
            if let Some(view) = controller.view() {
                view.set_annotation_mode(false);
            }
        }));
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
            zoom_combo: self.zoom_combo.clone(),
            first_btn: self.first_btn.clone(),
            prev_btn: self.prev_btn.clone(),
            next_btn: self.next_btn.clone(),
            last_btn: self.last_btn.clone(),
            zoom_out_btn: self.zoom_out_btn.clone(),
            zoom_in_btn: self.zoom_in_btn.clone(),
            zoom_reset_btn: self.zoom_reset_btn.clone(),
            zoom_fit_btn: self.zoom_fit_btn.clone(),
            rotate_left: self.rotate_left.clone(),
            rotate_right: self.rotate_right.clone(),
            annotate_mode: self.annotate_mode.clone(),
            save_btn: self.save_btn.clone(),
            annotation_toolbar: self.annotation_toolbar.clone(),
            active_tool_button: self.active_tool_button.clone(),
            select_btn: self.select_btn.clone(),
            highlight_btn: self.highlight_btn.clone(),
            underline_btn: self.underline_btn.clone(),
            strikeout_btn: self.strikeout_btn.clone(),
            text_annot_btn: self.text_annot_btn.clone(),
            free_text_btn: self.free_text_btn.clone(),
            draw_shape_btn: self.draw_shape_btn.clone(),
            ink_btn: self.ink_btn.clone(),
            color_btn: self.color_btn.clone(),
            stroke_spin: self.stroke_spin.clone(),
            close_annot_btn: self.close_annot_btn.clone(),
        }
    }
}