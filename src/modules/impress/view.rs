use crate::modules::impress::controller::ImpressController;
use crate::modules::impress::model::{Slide, SlideLayout, SlideObject, ShapeType, TextAlignment, SlideSizePreset};
use adw::prelude::*;
use cairo::{Context, Format, ImageSurface};
use gdk4::prelude::*;
use gdk4::{EventControllerKey, ModifierType, Key};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Orientation, ScrolledWindow, Label, Button, Toolbar, ToolButton, Separator,
    FlowBox, FlowBoxChild, DrawingArea, Paned, EventBox, GestureClick, GestureDrag,
    Overlay, Frame, AspectFrame, SpinButton, Adjustment, ComboBoxText, ColorButton,
};
use std::sync::Arc;

/// Impress view - presentation editor with Cairo-rendered canvas and thumbnail sidebar
pub struct ImpressView {
    container: GtkBox,
    main_paned: Paned,
    sidebar: GtkBox,
    slide_thumbnails: FlowBox,
    canvas_area: DrawingArea,
    controller: Option<Arc<ImpressController>>,
    // Toolbar
    toolbar: Toolbar,
    // Canvas state
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    // Selection
    selected_object: Option<String>,
    drag_state: DragState,
    // Property panel
    property_panel: Option<GtkBox>,
}

#[derive(Debug, Clone, Default)]
struct DragState {
    is_dragging: bool,
    drag_type: DragType,
    start_x: f64,
    start_y: f64,
    object_id: Option<String>,
    initial_x: f64,
    initial_y: f64,
    initial_width: f64,
    initial_height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DragType {
    #[default]
    None,
    Move,
    ResizeBottomRight,
    ResizeBottomLeft,
    ResizeTopRight,
    ResizeTopLeft,
    ResizeRight,
    ResizeLeft,
    ResizeBottom,
    ResizeTop,
    Rotate,
}

impl ImpressView {
    pub fn new(controller: Arc<ImpressController>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("impress-view");

        // Toolbar
        let toolbar = Self::create_toolbar();
        container.append(&toolbar);

        // Main paned (sidebar + canvas)
        let main_paned = Paned::new(Orientation::Horizontal);
        main_paned.set_wide_handle(true);
        main_paned.set_position(240);
        container.append(&main_paned);

        // Sidebar - slide thumbnails + property panel
        let sidebar = GtkBox::new(Orientation::Vertical, 6);
        sidebar.set_size_request(240, -1);
        sidebar.add_css_class("slide-sidebar");

        let sidebar_header = GtkBox::new(Orientation::Horizontal, 6);
        let sidebar_label = Label::new(Some("Slides"));
        sidebar_label.add_css_class("sidebar-title");
        sidebar_label.set_hexpand(true);
        sidebar_label.set_halign(gtk4::Align::Start);
        sidebar_header.append(&sidebar_label);

        let add_slide_btn = Button::from_icon_name("list-add-symbolic");
        add_slide_btn.add_css_class("flat");
        let controller_clone = controller.clone();
        add_slide_btn.connect_clicked(move |_| {
            controller_clone.add_slide(SlideLayout::Blank);
        });
        sidebar_header.append(&add_slide_btn);
        sidebar.append(&sidebar_header);

        let slide_thumbnails = FlowBox::new();
        slide_thumbnails.set_valign(gtk4::Align::Start);
        slide_thumbnails.set_max_children_per_line(1);
        slide_thumbnails.set_min_children_per_line(1);
        slide_thumbnails.set_selection_mode(gtk4::SelectionMode::Single);
        slide_thumbnails.add_css_class("slide-thumbnails");

        let thumbnails_scrolled = ScrolledWindow::new();
        thumbnails_scrolled.set_vexpand(true);
        thumbnails_scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        thumbnails_scrolled.set_child(Some(&slide_thumbnails));
        sidebar.append(&thumbnails_scrolled);

        main_paned.set_start_child(Some(&sidebar));

        // Canvas area with overlay for handles
        let canvas_overlay = Overlay::new();
        canvas_overlay.add_css_class("slide-canvas-overlay");

        // Drawing area for slide rendering
        let canvas_area = DrawingArea::new();
        canvas_area.set_vexpand(true);
        canvas_area.set_hexpand(true);
        canvas_area.set_can_focus(true);
        canvas_area.add_css_class("slide-canvas");
        canvas_overlay.set_child(Some(&canvas_area));

        // Property panel (initially hidden, shown when object selected)
        let property_panel = Self::create_property_panel();
        property_panel.set_visible(false);
        canvas_overlay.add_overlay(&property_panel);

        main_paned.set_end_child(Some(&canvas_overlay));

        let view = Self {
            container,
            main_paned,
            sidebar,
            slide_thumbnails,
            canvas_area,
            controller: Some(controller),
            toolbar,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            selected_object: None,
            drag_state: DragState::default(),
            property_panel: Some(property_panel),
        };

        view.connect_signals();
        view.refresh_thumbnails();
        view
    }

    fn create_toolbar() -> Toolbar {
        let toolbar = Toolbar::new();
        toolbar.add_css_class("impress-toolbar");

        // File/Slide operations
        let new_slide_btn = ToolButton::new(Some("document-new-symbolic"));
        new_slide_btn.set_tooltip_text(Some("New Slide (Ctrl+M)"));
        toolbar.append(&new_slide_btn);

        let duplicate_slide_btn = ToolButton::new(Some("document-duplicate-symbolic"));
        duplicate_slide_btn.set_tooltip_text(Some("Duplicate Slide (Ctrl+D)"));
        toolbar.append(&duplicate_slide_btn);

        let delete_slide_btn = ToolButton::new(Some("edit-delete-symbolic"));
        delete_slide_btn.set_tooltip_text(Some("Delete Slide (Delete)"));
        toolbar.append(&delete_slide_btn);

        toolbar.append(&Separator::new());

        // Layout
        let layout_combo = ComboBoxText::new();
        for (name, _layout) in &[
            ("Blank", SlideLayout::Blank),
            ("Title", SlideLayout::Title),
            ("Title & Content", SlideLayout::TitleContent),
            ("Two Content", SlideLayout::TwoContent),
            ("Comparison", SlideLayout::Comparison),
            ("Title Only", SlideLayout::TitleOnly),
            ("Section Header", SlideLayout::SectionHeader),
        ] {
            layout_combo.append_text(name);
        }
        layout_combo.set_active_id(Some("0"));
        let layout_item = gtk4::ToolItem::new();
        layout_item.set_child(Some(&layout_combo));
        toolbar.append(&layout_item);

        let apply_layout_btn = ToolButton::new(Some("view-grid-symbolic"));
        apply_layout_btn.set_tooltip_text(Some("Apply Layout"));
        toolbar.append(&apply_layout_btn);

        toolbar.append(&Separator::new());

        // Insert objects
        let text_box_btn = ToolButton::new(Some("format-text-direction-ltr-symbolic"));
        text_box_btn.set_tooltip_text(Some("Insert Text Box (T)"));
        toolbar.append(&text_box_btn);

        let image_btn = ToolButton::new(Some("insert-image-symbolic"));
        image_btn.set_tooltip_text(Some("Insert Image (I)"));
        toolbar.append(&image_btn);

        let shape_combo = ComboBoxText::new();
        for name in &[
            "Rectangle", "Rounded Rectangle", "Ellipse", "Line",
            "Arrow", "Triangle", "Diamond", "Star", "Hexagon", "Cloud"
        ] {
            shape_combo.append_text(name);
        }
        shape_combo.set_active_id(Some("0"));
        let shape_item = gtk4::ToolItem::new();
        shape_item.set_child(Some(&shape_combo));
        toolbar.append(&shape_item);

        let insert_shape_btn = ToolButton::new(Some("insert-object-symbolic"));
        insert_shape_btn.set_tooltip_text(Some("Insert Shape"));
        toolbar.append(&insert_shape_btn);

        let table_btn = ToolButton::new(Some("insert-table-symbolic"));
        table_btn.set_tooltip_text(Some("Insert Table"));
        toolbar.append(&table_btn);

        let connector_btn = ToolButton::new(Some("insert-link-symbolic"));
        connector_btn.set_tooltip_text(Some("Insert Connector"));
        toolbar.append(&connector_btn);

        toolbar.append(&Separator::new());

        // Z-order
        let bring_front_btn = ToolButton::new(Some("object-rotate-right-symbolic"));
        bring_front_btn.set_tooltip_text(Some("Bring to Front (Ctrl+Shift+]"));
        toolbar.append(&bring_front_btn);

        let send_back_btn = ToolButton::new(Some("object-rotate-left-symbolic"));
        send_back_btn.set_tooltip_text(Some("Send to Back (Ctrl+Shift+[)"));
        toolbar.append(&send_back_btn);

        toolbar.append(&Separator::new());

        // Zoom
        let zoom_out_btn = ToolButton::new(Some("zoom-out-symbolic"));
        zoom_out_btn.set_tooltip_text(Some("Zoom Out (Ctrl+-)"));
        toolbar.append(&zoom_out_btn);

        let zoom_combo = ComboBoxText::new();
        for zoom in &["25%", "50%", "75%", "100%", "150%", "200%", "Fit"] {
            zoom_combo.append_text(zoom);
        }
        zoom_combo.set_active_id(Some("3")); // 100%
        let zoom_item = gtk4::ToolItem::new();
        zoom_item.set_child(Some(&zoom_combo));
        toolbar.append(&zoom_item);

        let zoom_in_btn = ToolButton::new(Some("zoom-in-symbolic"));
        zoom_in_btn.set_tooltip_text(Some("Zoom In (Ctrl+=)"));
        toolbar.append(&zoom_in_btn);

        let zoom_reset_btn = ToolButton::new(Some("zoom-original-symbolic"));
        zoom_reset_btn.set_tooltip_text(Some("Reset Zoom (Ctrl+0)"));
        toolbar.append(&zoom_reset_btn);

        toolbar.append(&Separator::new());

        // Presentation
        let present_btn = ToolButton::new(Some("media-playback-start-symbolic"));
        present_btn.set_tooltip_text(Some("Start Presentation (F5)"));
        toolbar.append(&present_btn);

        let present_from_current_btn = ToolButton::new(Some("go-next-symbolic"));
        present_from_current_btn.set_tooltip_text(Some("Present from Current Slide (Shift+F5)"));
        toolbar.append(&present_from_current_btn);

        // Store references for signal connections (would be done via controller)
        toolbar
    }

    fn create_property_panel() -> GtkBox {
        let panel = GtkBox::new(Orientation::Vertical, 8);
        panel.add_css_class("property-panel");
        panel.set_size_request(280, -1);
        panel.set_margin_top(12);
        panel.set_margin_bottom(12);
        panel.set_margin_end(12);
        panel.set_valign(gtk4::Align::Start);
        panel.set_halign(gtk4::Align::End);

        // Title
        let title = Label::new(Some("Properties"));
        title.add_css_class("panel-title");
        title.set_halign(gtk4::Align::Start);
        panel.append(&title);

        // Position/Size
        let pos_frame = Frame::new(Some("Position & Size"));
        let pos_grid = gtk4::Grid::new();
        pos_grid.set_row_spacing(4);
        pos_grid.set_column_spacing(8);
        pos_grid.set_margin_top(8);
        pos_grid.set_margin_bottom(8);
        pos_grid.set_margin_start(8);
        pos_grid.set_margin_end(8);

        let x_label = Label::new(Some("X:"));
        x_label.set_halign(gtk4::Align::End);
        let x_spin = SpinButton::new(Some(&Adjustment::new(0.0, -10000.0, 10000.0, 1.0, 10.0, 0.0)), 1.0, 1);
        x_spin.set_width_chars(8);
        pos_grid.attach(&x_label, 0, 0, 1, 1);
        pos_grid.attach(&x_spin, 1, 0, 1, 1);

        let y_label = Label::new(Some("Y:"));
        y_label.set_halign(gtk4::Align::End);
        let y_spin = SpinButton::new(Some(&Adjustment::new(0.0, -10000.0, 10000.0, 1.0, 10.0, 0.0)), 1.0, 1);
        y_spin.set_width_chars(8);
        pos_grid.attach(&y_label, 0, 1, 1, 1);
        pos_grid.attach(&y_spin, 1, 1, 1, 1);

        let w_label = Label::new(Some("Width:"));
        w_label.set_halign(gtk4::Align::End);
        let w_spin = SpinButton::new(Some(&Adjustment::new(100.0, 1.0, 10000.0, 1.0, 10.0, 0.0)), 1.0, 1);
        w_spin.set_width_chars(8);
        pos_grid.attach(&w_label, 0, 2, 1, 1);
        pos_grid.attach(&w_spin, 1, 2, 1, 1);

        let h_label = Label::new(Some("Height:"));
        h_label.set_halign(gtk4::Align::End);
        let h_spin = SpinButton::new(Some(&Adjustment::new(100.0, 1.0, 10000.0, 1.0, 10.0, 0.0)), 1.0, 1);
        h_spin.set_width_chars(8);
        pos_grid.attach(&h_label, 0, 3, 1, 1);
        pos_grid.attach(&h_spin, 1, 3, 1, 1);

        let rot_label = Label::new(Some("Rotation:"));
        rot_label.set_halign(gtk4::Align::End);
        let rot_spin = SpinButton::new(Some(&Adjustment::new(0.0, -360.0, 360.0, 1.0, 15.0, 0.0)), 1.0, 1);
        rot_spin.set_width_chars(8);
        pos_grid.attach(&rot_label, 0, 4, 1, 1);
        pos_grid.attach(&rot_spin, 1, 4, 1, 1);

        pos_frame.set_child(Some(&pos_grid));
        panel.append(&pos_frame);

        // Appearance
        let app_frame = Frame::new(Some("Appearance"));
        let app_box = GtkBox::new(Orientation::Vertical, 4);
        app_box.set_margin_top(8);
        app_box.set_margin_bottom(8);
        app_box.set_margin_start(8);
        app_box.set_margin_end(8);

        // Fill color
        let fill_box = GtkBox::new(Orientation::Horizontal, 8);
        let fill_label = Label::new(Some("Fill:"));
        fill_label.set_width_chars(8);
        let fill_color = ColorButton::new();
        fill_color.set_use_alpha(true);
        fill_box.append(&fill_label);
        fill_box.append(&fill_color);
        app_box.append(&fill_box);

        // Stroke color
        let stroke_box = GtkBox::new(Orientation::Horizontal, 8);
        let stroke_label = Label::new(Some("Stroke:"));
        stroke_label.set_width_chars(8);
        let stroke_color = ColorButton::new();
        stroke_color.set_use_alpha(true);
        stroke_box.append(&stroke_label);
        stroke_box.append(&stroke_color);
        app_box.append(&stroke_box);

        // Stroke width
        let sw_box = GtkBox::new(Orientation::Horizontal, 8);
        let sw_label = Label::new(Some("Stroke W:"));
        sw_label.set_width_chars(8);
        let sw_spin = SpinButton::new(Some(&Adjustment::new(1.0, 0.0, 50.0, 0.5, 1.0, 0.0)), 0.5, 1);
        sw_spin.set_width_chars(6);
        sw_box.append(&sw_label);
        sw_box.append(&sw_spin);
        app_box.append(&sw_box);

        app_frame.set_child(Some(&app_box));
        panel.append(&app_frame);

        // Text properties (for text boxes)
        let text_frame = Frame::new(Some("Text"));
        let text_box = GtkBox::new(Orientation::Vertical, 4);
        text_box.set_margin_top(8);
        text_box.set_margin_bottom(8);
        text_box.set_margin_start(8);
        text_box.set_margin_end(8);

        let font_combo = ComboBoxText::new();
        for family in &["Calibri", "Arial", "Helvetica", "Times New Roman", "Georgia", "Verdana"] {
            font_combo.append_text(family);
        }
        font_combo.set_active_id(Some("0"));
        text_box.append(&font_combo);

        let size_box = GtkBox::new(Orientation::Horizontal, 8);
        let size_label = Label::new(Some("Size:"));
        size_label.set_width_chars(6);
        let size_spin = SpinButton::new(Some(&Adjustment::new(18.0, 6.0, 144.0, 1.0, 2.0, 0.0)), 1.0, 0);
        size_spin.set_width_chars(6);
        size_box.append(&size_label);
        size_box.append(&size_spin);
        text_box.append(&size_box);

        let bold_btn = ToolButton::new(Some("format-text-bold-symbolic"));
        let italic_btn = ToolButton::new(Some("format-text-italic-symbolic"));
        let align_box = GtkBox::new(Orientation::Horizontal, 4);
        align_box.append(&bold_btn);
        align_box.append(&italic_btn);
        text_box.append(&align_box);

        text_frame.set_child(Some(&text_box));
        panel.append(&text_frame);

        panel
    }

    fn connect_signals(&self) {
        let controller = self.controller.clone().unwrap();
        let canvas_area = self.canvas_area.clone();

        // Canvas drawing
        canvas_area.set_draw_func(move |area, cr, width, height| {
            controller.draw_slide(cr, width, height);
        });

        // Thumbnail selection
        self.slide_thumbnails.connect_selected_children_changed(move |flowbox| {
            if let Some(child) = flowbox.selected_children().first() {
                if let Some(index) = child.data::<usize>("slide-index") {
                    controller.set_active_slide(index);
                }
            }
        });

        // Keyboard shortcuts
        let key_controller = EventControllerKey::new();
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        key_controller.connect_key_pressed(move |_, keyval, keycode, state| {
            view_clone.handle_key_press(keyval, state, &controller_clone)
        });
        canvas_area.add_controller(key_controller);

        // Mouse/touch interaction
        let click_gesture = GestureClick::new();
        click_gesture.set_button(0);
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        click_gesture.connect_pressed(move |_, n_press, x, y| {
            if n_press == 1 {
                view_clone.handle_canvas_click(x, y, &controller_clone);
            } else if n_press == 2 {
                view_clone.handle_canvas_double_click(x, y, &controller_clone);
            }
        });
        canvas_area.add_controller(click_gesture);

        let drag_gesture = GestureDrag::new();
        drag_gesture.set_button(gdk4::BUTTON_PRIMARY);
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        drag_gesture.connect_drag_begin(move |_, x, y| {
            view_clone.handle_drag_begin(x, y, &controller_clone);
        });
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        drag_gesture.connect_drag_update(move |_, x, y| {
            view_clone.handle_drag_update(x, y, &controller_clone);
        });
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        drag_gesture.connect_drag_end(move |_, x, y| {
            view_clone.handle_drag_end(x, y, &controller_clone);
        });
        canvas_area.add_controller(drag_gesture);

        // Scroll zoom
        let scroll_controller = gtk4::EventControllerScroll::new(
            gtk4::EventControllerScrollFlags::VERTICAL | gtk4::EventControllerScrollFlags::DISCRETE
        );
        let controller_clone = controller.clone();
        let view_clone = self.clone();
        scroll_controller.connect_scroll(move |_, dx, dy| {
            view_clone.handle_scroll(dx, dy, &controller_clone);
        });
        canvas_area.add_controller(scroll_controller);
    }

    fn handle_key_press(&self, keyval: u32, state: ModifierType, controller: &Arc<ImpressController>) -> glib::Propagation {
        let ctrl = state.contains(ModifierType::CONTROL_MASK);
        let shift = state.contains(ModifierType::SHIFT_MASK);

        match (keyval, ctrl, shift) {
            // Slide navigation
            (Key::PageUp, false, _) => { controller.prev_slide(); glib::Propagation::Stop }
            (Key::PageDown, false, _) => { controller.next_slide(); glib::Propagation::Stop }
            (Key::Home, false, _) => { controller.first_slide(); glib::Propagation::Stop }
            (Key::End, false, _) => { controller.last_slide(); glib::Propagation::Stop }

            // Slide operations
            (Key::m, true, _) => { controller.add_slide(SlideLayout::Blank); glib::Propagation::Stop } // Ctrl+M
            (Key::d, true, _) => { controller.duplicate_slide(); glib::Propagation::Stop } // Ctrl+D
            (Key::Delete, false, _) => { controller.delete_slide(); glib::Propagation::Stop }

            // Object operations
            (Key::t, false, _) => { controller.insert_text_box(); glib::Propagation::Stop }
            (Key::i, false, _) => { controller.insert_image(); glib::Propagation::Stop }
            (Key::s, false, _) => { controller.insert_shape(ShapeType::Rectangle); glib::Propagation::Stop }

            // Z-order
            (Key::bracketright, true, true) => { controller.bring_to_front(); glib::Propagation::Stop } // Ctrl+Shift+]
            (Key::bracketleft, true, true) => { controller.send_to_back(); glib::Propagation::Stop } // Ctrl+Shift+[

            // Zoom
            (Key::equal, true, _) => { controller.zoom_in(); glib::Propagation::Stop } // Ctrl+=
            (Key::minus, true, _) => { controller.zoom_out(); glib::Propagation::Stop } // Ctrl+-
            (Key::Key_0, true, _) => { controller.zoom_reset(); glib::Propagation::Stop } // Ctrl+0

            // Presentation
            (Key::F5, false, _) => { controller.start_presentation(); glib::Propagation::Stop }
            (Key::F5, false, true) => { controller.start_presentation_from_current(); glib::Propagation::Stop } // Shift+F5

            // Escape - deselect
            (Key::Escape, false, _) => { controller.deselect_all(); glib::Propagation::Stop }

            _ => glib::Propagation::Proceed,
        }
    }

    fn handle_canvas_click(&self, x: f64, y: f64, controller: &Arc<ImpressController>) {
        // Convert canvas coordinates to slide coordinates
        let slide_x = (x - self.pan_x) / self.zoom;
        let slide_y = (y - self.pan_y) / self.zoom;

        controller.handle_canvas_click(slide_x, slide_y);
    }

    fn handle_canvas_double_click(&self, x: f64, y: f64, controller: &Arc<ImpressController>) {
        let slide_x = (x - self.pan_x) / self.zoom;
        let slide_y = (y - self.pan_y) / self.zoom;
        controller.handle_canvas_double_click(slide_x, slide_y);
    }

    fn handle_drag_begin(&self, x: f64, y: f64, controller: &Arc<ImpressController>) {
        let slide_x = (x - self.pan_x) / self.zoom;
        let slide_y = (y - self.pan_y) / self.zoom;
        controller.handle_drag_begin(slide_x, slide_y);
    }

    fn handle_drag_update(&self, x: f64, y: f64, controller: &Arc<ImpressController>) {
        let slide_x = (x - self.pan_x) / self.zoom;
        let slide_y = (y - self.pan_y) / self.zoom;
        controller.handle_drag_update(slide_x, slide_y);
    }

    fn handle_drag_end(&self, x: f64, y: f64, controller: &Arc<ImpressController>) {
        let slide_x = (x - self.pan_x) / self.zoom;
        let slide_y = (y - self.pan_y) / self.zoom;
        controller.handle_drag_end(slide_x, slide_y);
    }

    fn handle_scroll(&self, dx: f64, dy: f64, controller: &Arc<ImpressController>) {
        if dy > 0.0 {
            controller.zoom_in();
        } else if dy < 0.0 {
            controller.zoom_out();
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    /// Refresh slide thumbnails
    pub fn refresh_thumbnails(&self) {
        let controller = self.controller.as_ref().unwrap();
        let model = controller.model();

        // Clear existing
        while let Some(child) = self.slide_thumbnails.first_child() {
            self.slide_thumbnails.remove(&child);
        }

        // Add thumbnails
        for (idx, slide) in model.slides().iter().enumerate() {
            let child = FlowBoxChild::new();
            child.set_data("slide-index", idx);

            let thumb_box = GtkBox::new(Orientation::Vertical, 4);
            thumb_box.add_css_class("slide-thumbnail");

            // Render thumbnail using Cairo (simplified - would render actual slide)
            let thumb_img = DrawingArea::new();
            thumb_img.set_size_request(220, 124);
            thumb_img.add_css_class("slide-thumb-image");
            let slide_clone = slide.clone();
            thumb_img.set_draw_func(move |area, cr, width, height| {
                Self::draw_slide_thumbnail(cr, width, height, &slide_clone);
            });
            thumb_box.append(&thumb_img);

            // Slide number
            let num_label = Label::new(Some(&format!("Slide {}", idx + 1)));
            num_label.add_css_class("slide-thumb-number");
            thumb_box.append(&num_label);

            child.set_child(Some(&thumb_box));
            self.slide_thumbnails.append(&child);
        }

        // Select active slide
        let active = *model.active_slide.read();
        if let Some(child) = self.slide_thumbnails
            .children()
            .into_iter()
            .find(|c| c.data::<usize>("slide-index") == Some(active))
        {
            self.slide_thumbnails.select_child(Some(&child));
        }
    }

    fn draw_slide_thumbnail(cr: &Context, width: i32, height: i32, slide: &Arc<Slide>) {
        // Background
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.rectangle(0.0, 0.0, width as f64, height as f64);
        cr.fill().ok();

        // Slide border
        cr.set_source_rgb(0.8, 0.8, 0.8);
        cr.set_line_width(1.0);
        cr.rectangle(0.5, 0.5, width as f64 - 1.0, height as f64 - 1.0);
        cr.stroke().ok();

        // Render objects (simplified)
        let objects = slide.objects_in_z_order();
        let scale_x = (width as f64 - 20.0) / 960.0;
        let scale_y = (height as f64 - 20.0) / 540.0;
        let scale = scale_x.min(scale_y);
        let offset_x = (width as f64 - 960.0 * scale) / 2.0;
        let offset_y = (height as f64 - 540.0 * scale) / 2.0;

        cr.save().ok();
        cr.translate(offset_x, offset_y);
        cr.scale(scale, scale);

        for obj in objects {
            Self::draw_object(cr, &obj);
        }

        cr.restore().ok();
    }

    fn draw_object(cr: &Context, obj: &SlideObject) {
        match obj {
            SlideObject::TextBox { x, y, width, height, content, font_size, color, alignment, bold, italic, .. } => {
                cr.set_source_rgb(0.0, 0.0, 0.0);
                cr.rectangle(*x, *y, *width, *height);
                cr.stroke().ok();

                // Draw text (simplified)
                let layout = pangocairo::functions::create_layout(cr);
                let mut desc = pango::FontDescription::new();
                desc.set_family("Sans");
                desc.set_size((*font_size * pango::SCALE as f64) as i32);
                if *bold { desc.set_weight(pango::Weight::Bold); }
                if *italic { desc.set_style(pango::Style::Italic); }
                layout.set_font_description(Some(&desc));
                layout.set_text(content);

                let align = match alignment {
                    TextAlignment::Left => pango::Alignment::Left,
                    TextAlignment::Center => pango::Alignment::Center,
                    TextAlignment::Right => pango::Alignment::Right,
                    TextAlignment::Justify => pango::Alignment::Left,
                };
                layout.set_alignment(align);

                cr.save().ok();
                cr.translate(*x + 4.0, *y + 4.0);
                pangocairo::functions::show_layout(cr, &layout);
                cr.restore().ok();
            }
            SlideObject::Shape { x, y, width, height, shape_type, fill_color, stroke_color, stroke_width, rotation } => {
                cr.save().ok();
                cr.translate(*x + *width / 2.0, *y + *height / 2.0);
                cr.rotate(*rotation);
                cr.translate(-*width / 2.0, -*height / 2.0);

                if let Some(fill) = fill_color {
                    Self::parse_color(fill).map(|(r,g,b,a)| cr.set_source_rgba(r,g,b,a));
                    Self::draw_shape_path(cr, *shape_type, 0.0, 0.0, *width, *height);
                    cr.fill_preserve().ok();
                }

                if let Some(stroke) = stroke_color {
                    Self::parse_color(stroke).map(|(r,g,b,a)| cr.set_source_rgba(r,g,b,a));
                    cr.set_line_width(*stroke_width);
                    Self::draw_shape_path(cr, *shape_type, 0.0, 0.0, *width, *height);
                    cr.stroke().ok();
                } else if fill_color.is_none() {
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                    cr.set_line_width(1.0);
                    Self::draw_shape_path(cr, *shape_type, 0.0, 0.0, *width, *height);
                    cr.stroke().ok();
                }

                cr.restore().ok();
            }
            SlideObject::Image { x, y, width, height, .. } => {
                cr.rectangle(*x, *y, *width, *height);
                cr.set_source_rgb(0.9, 0.9, 0.9);
                cr.fill_preserve().ok();
                cr.set_source_rgb(0.5, 0.5, 0.5);
                cr.set_line_width(1.0);
                cr.stroke().ok();
                // Draw image placeholder icon
                cr.move_to(*x + *width/2.0 - 10.0, *y + *height/2.0);
                cr.line_to(*x + *width/2.0 + 10.0, *y + *height/2.0);
                cr.move_to(*x + *width/2.0, *y + *height/2.0 - 10.0);
                cr.line_to(*x + *width/2.0, *y + *height/2.0 + 10.0);
                cr.stroke().ok();
            }
            SlideObject::Table { x, y, width, height, rows, cols, cells } => {
                let cell_w = *width / *cols as f64;
                let cell_h = *height / *rows as f64;
                for row in 0..*rows {
                    for col in 0..*cols {
                        let cx = *x + col as f64 * cell_w;
                        let cy = *y + row as f64 * cell_h;
                        cr.rectangle(cx, cy, cell_w, cell_h);
                        cr.set_source_rgb(0.95, 0.95, 0.95);
                        cr.fill_preserve().ok();
                        cr.set_source_rgb(0.7, 0.7, 0.7);
                        cr.set_line_width(0.5);
                        cr.stroke().ok();
                    }
                }
            }
            SlideObject::Connector { start, end, stroke_color, stroke_width, style } => {
                if let Some(color) = stroke_color {
                    Self::parse_color(color).map(|(r,g,b,a)| cr.set_source_rgba(r,g,b,a));
                }
                cr.set_line_width(*stroke_width);

                match style {
                    ConnectorStyle::Straight => {
                        cr.move_to(start.x, start.y);
                        cr.line_to(end.x, end.y);
                    }
                    ConnectorStyle::Elbow => {
                        let mid_x = (start.x + end.x) / 2.0;
                        cr.move_to(start.x, start.y);
                        cr.line_to(mid_x, start.y);
                        cr.line_to(mid_x, end.y);
                        cr.line_to(end.x, end.y);
                    }
                    ConnectorStyle::Curved => {
                        let ctrl_x = (start.x + end.x) / 2.0;
                        let ctrl_y = (start.y + end.y) / 2.0;
                        cr.move_to(start.x, start.y);
                        cr.curve_to(ctrl_x, start.y, ctrl_x, end.y, end.x, end.y);
                    }
                }
                cr.stroke().ok();
            }
        }
    }

    fn draw_shape_path(cr: &Context, shape_type: ShapeType, x: f64, y: f64, width: f64, height: f64) {
        match shape_type {
            ShapeType::Rectangle => {
                cr.rectangle(x, y, width, height);
            }
            ShapeType::RoundedRectangle => {
                let radius = 10.0_f64.min(width.min(height) / 4.0);
                cr.move_to(x + radius, y);
                cr.line_to(x + width - radius, y);
                cr.arc(x + width - radius, y + radius, radius, -std::f64::consts::FRAC_PI_2, 0.0);
                cr.line_to(x + width, y + height - radius);
                cr.arc(x + width - radius, y + height - radius, radius, 0.0, std::f64::consts::FRAC_PI_2);
                cr.line_to(x + radius, y + height);
                cr.arc(x + radius, y + height - radius, radius, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
                cr.line_to(x, y + radius);
                cr.arc(x + radius, y + radius, radius, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
                cr.close_path();
            }
            ShapeType::Ellipse => {
                cr.save().ok();
                cr.translate(x + width/2.0, y + height/2.0);
                cr.scale(width/2.0, height/2.0);
                cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * std::f64::consts::PI);
                cr.restore().ok();
            }
            ShapeType::Line => {
                cr.move_to(x, y + height/2.0);
                cr.line_to(x + width, y + height/2.0);
            }
            ShapeType::Arrow => {
                cr.move_to(x, y + height/2.0);
                cr.line_to(x + width - 15.0, y + height/2.0);
                cr.line_to(x + width - 15.0, y);
                cr.line_to(x + width, y + height/2.0);
                cr.line_to(x + width - 15.0, y + height);
                cr.line_to(x + width - 15.0, y + height/2.0);
                cr.close_path();
            }
            ShapeType::Triangle => {
                cr.move_to(x + width/2.0, y);
                cr.line_to(x + width, y + height);
                cr.line_to(x, y + height);
                cr.close_path();
            }
            ShapeType::Diamond => {
                cr.move_to(x + width/2.0, y);
                cr.line_to(x + width, y + height/2.0);
                cr.line_to(x + width/2.0, y + height);
                cr.line_to(x, y + height/2.0);
                cr.close_path();
            }
            ShapeType::Star => {
                let cx = x + width/2.0;
                let cy = y + height/2.0;
                let r1 = width/2.0;
                let r2 = width/4.0;
                for i in 0..10 {
                    let angle = i as f64 * std::f64::consts::PI / 5.0 - std::f64::consts::FRAC_PI_2;
                    let r = if i % 2 == 0 { r1 } else { r2 };
                    let px = cx + r * angle.cos();
                    let py = cy + r * angle.sin();
                    if i == 0 { cr.move_to(px, py); } else { cr.line_to(px, py); }
                }
                cr.close_path();
            }
            ShapeType::Hexagon => {
                let cx = x + width/2.0;
                let cy = y + height/2.0;
                let r = width/2.0.min(height/2.0);
                for i in 0..6 {
                    let angle = i as f64 * std::f64::consts::PI / 3.0 - std::f64::consts::FRAC_PI_2;
                    let px = cx + r * angle.cos();
                    let py = cy + r * angle.sin();
                    if i == 0 { cr.move_to(px, py); } else { cr.line_to(px, py); }
                }
                cr.close_path();
            }
            ShapeType::Cloud => {
                // Simplified cloud shape
                let cx = x + width/2.0;
                let cy = y + height/2.0;
                let r = width/2.0.min(height/2.0);
                cr.move_to(cx, cy - r);
                for i in 1..8 {
                    let angle = i as f64 * 2.0 * std::f64::consts::PI / 7.0 - std::f64::consts::FRAC_PI_2;
                    let px = cx + r * angle.cos();
                    let py = cy + r * angle.sin() * 0.7;
                    cr.line_to(px, py);
                }
                cr.close_path();
            }
            _ => {
                cr.rectangle(x, y, width, height);
            }
        }
    }

    fn parse_color(color: &str) -> Option<(f64, f64, f64, f64)> {
        // Parse hex color (#RRGGBB or #RRGGBBAA)
        let color = color.trim_start_matches('#');
        if color.len() == 6 {
            let r = u8::from_str_radix(&color[0..2], 16).ok()?;
            let g = u8::from_str_radix(&color[2..4], 16).ok()?;
            let b = u8::from_str_radix(&color[4..6], 16).ok()?;
            Some((r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0))
        } else if color.len() == 8 {
            let r = u8::from_str_radix(&color[0..2], 16).ok()?;
            let g = u8::from_str_radix(&color[2..4], 16).ok()?;
            let b = u8::from_str_radix(&color[4..6], 16).ok()?;
            let a = u8::from_str_radix(&color[6..8], 16).ok()?;
            Some((r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, a as f64 / 255.0))
        } else {
            None
        }
    }

    /// Queue a redraw of the canvas
    pub fn queue_draw(&self) {
        self.canvas_area.queue_draw();
    }

    /// Update zoom level
    pub fn set_zoom(&mut self, zoom: f64) {
        self.zoom = zoom.clamp(0.1, 5.0);
        self.queue_draw();
    }

    /// Update pan
    pub fn set_pan(&mut self, x: f64, y: f64) {
        self.pan_x = x;
        self.pan_y = y;
        self.queue_draw();
    }
}

impl Clone for ImpressView {
    fn clone(&self) -> Self {
        Self {
            container: self.container.clone(),
            main_paned: self.main_paned.clone(),
            sidebar: self.sidebar.clone(),
            slide_thumbnails: self.slide_thumbnails.clone(),
            canvas_area: self.canvas_area.clone(),
            controller: self.controller.clone(),
            toolbar: self.toolbar.clone(),
            zoom: self.zoom,
            pan_x: self.pan_x,
            pan_y: self.pan_y,
            selected_object: self.selected_object.clone(),
            drag_state: self.drag_state.clone(),
            property_panel: self.property_panel.clone(),
        }
    }
}