use crate::modules::impress::model::{
    ImpressModel, Slide, SlideLayout, SlideObject, ShapeType, TextAlignment,
    SlideSizePreset, ConnectorStyle, SlideTransition, TransitionType
};
use crate::modules::impress::view::ImpressView;
use crate::modules::impress::pdf_export::export_impress_to_pdf;
use crate::core::{Document, TabId, DocumentType};
use adw::prelude::*;
use cairo::Context;
use gdk4::prelude::*;
use gtk4::prelude::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::cell::RefCell;

/// Commands for Impress undo/redo
#[derive(Debug, Clone)]
enum ImpressCommand {
    AddSlide { index: usize, slide: Arc<Slide> },
    DeleteSlide { index: usize, slide: Arc<Slide> },
    MoveSlide { from: usize, to: usize },
    AddObject { slide_index: usize, object: SlideObject },
    DeleteObject { slide_index: usize, object_id: String, object: SlideObject },
    ModifyObject { slide_index: usize, object_id: String, old_obj: SlideObject, new_obj: SlideObject },
    SetActiveSlide { from: usize, to: usize },
    ModifySlide { index: usize, old_slide: Arc<Slide>, new_slide: Arc<Slide> },
    SelectObject { object_id: Option<String> },
}

impl ImpressCommand {
    fn execute(&self, model: &mut ImpressModel) {
        match self {
            ImpressCommand::AddSlide { index, slide } => {
                model.insert_slide(*index, slide.clone());
            }
            ImpressCommand::DeleteSlide { index, slide: _ } => {
                model.remove_slide(*index);
            }
            ImpressCommand::MoveSlide { from, to } => {
                model.move_slide(*from, *to);
            }
            ImpressCommand::AddObject { slide_index, object } => {
                if let Some(slide) = model.get_slide(*slide_index) {
                    slide.add_object(object.clone());
                }
            }
            ImpressCommand::DeleteObject { slide_index, object_id, object: _ } => {
                if let Some(slide) = model.get_slide(*slide_index) {
                    slide.remove_object(object_id);
                }
            }
            ImpressCommand::ModifyObject { slide_index, object_id, old_obj: _, new_obj } => {
                if let Some(slide) = model.get_slide(*slide_index) {
                    slide.update_object(object_id, new_obj.clone());
                }
            }
            ImpressCommand::SetActiveSlide { from: _, to } => {
                *model.active_slide.write() = *to;
            }
            ImpressCommand::ModifySlide { index, old_slide: _, new_slide } => {
                if index < model.slides().len() {
                    model.slides_mut()[*index] = new_slide.clone();
                }
            }
            ImpressCommand::SelectObject { object_id: _ } => {
                // Selection state is not persisted in model
            }
        }
    }

    fn undo(&self, model: &mut ImpressModel) {
        match self {
            ImpressCommand::AddSlide { index, slide: _ } => {
                model.remove_slide(*index);
            }
            ImpressCommand::DeleteSlide { index, slide } => {
                model.insert_slide(*index, slide.clone());
            }
            ImpressCommand::MoveSlide { from, to } => {
                model.move_slide(*to, *from);
            }
            ImpressCommand::AddObject { slide_index, object } => {
                if let Some(slide) = model.get_slide(*slide_index) {
                    slide.remove_object(&object.id);
                }
            }
            ImpressCommand::DeleteObject { slide_index, object_id, object } => {
                if let Some(slide) = model.get_slide(*slide_index) {
                    slide.add_object(object.clone());
                }
            }
            ImpressCommand::ModifyObject { slide_index, object_id, old_obj, new_obj: _ } => {
                if let Some(slide) = model.get_slide(*slide_index) {
                    slide.update_object(object_id, old_obj.clone());
                }
            }
            ImpressCommand::SetActiveSlide { from, to: _ } => {
                *model.active_slide.write() = *from;
            }
            ImpressCommand::ModifySlide { index, old_slide, new_slide: _ } => {
                if index < model.slides().len() {
                    model.slides_mut()[*index] = old_slide.clone();
                }
            }
            ImpressCommand::SelectObject { object_id: _ } => {
                // Selection state is not persisted in model
            }
        }
    }
}

/// Impress Controller - handles user interactions, coordinates model and view
pub struct ImpressController {
    model: Arc<ImpressModel>,
    view: RefCell<Option<Arc<ImpressView>>>,
    tab_id: TabId,
    // Selected object ID
    selected_object: Mutex<Option<String>>,
    // Undo/Redo stacks
    undo_stack: Mutex<Vec<ImpressCommand>>,
    redo_stack: Mutex<Vec<ImpressCommand>>,
    // Drag state
    drag_state: Mutex<DragState>,
}

#[derive(Debug, Clone, Default)]
struct DragState {
    active: bool,
    drag_type: DragType,
    start_x: f64,
    start_y: f64,
    object_id: Option<String>,
    handle: Option<ResizeHandle>,
    initial_x: f64,
    initial_y: f64,
    initial_width: f64,
    initial_height: f64,
    initial_rotation: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DragType {
    #[default]
    None,
    Pan,
    MoveObject,
    ResizeObject,
    RotateObject,
    CreateConnector,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Rotate,
}

impl ImpressController {
    pub fn new(tab_id: TabId) -> Arc<Self> {
        let model = Arc::new(ImpressModel::new());
        let controller = Arc::new(Self {
            model,
            view: RefCell::new(None),
            tab_id,
            undo_stack: Mutex::new(Vec::new()),
            redo_stack: Mutex::new(Vec::new()),
            drag_state: Mutex::new(DragState::default()),
        });
        controller
    }

    pub fn model(&self) -> Arc<ImpressModel> {
        self.model.clone()
    }

    pub fn set_view(&self, view: Arc<ImpressView>) {
        *self.view.borrow_mut() = Some(view);
    }

    pub fn view(&self) -> Option<Arc<ImpressView>> {
        self.view.borrow().clone()
    }

    pub fn tab_id(&self) -> TabId {
        self.tab_id
    }

    /// Get currently selected object ID
    pub fn selected_object(&self) -> Option<String> {
        self.selected_object.lock().unwrap().clone()
    }

    /// Set selected object
    fn select_object(&self, object_id: Option<String>) {
        *self.selected_object.lock().unwrap() = object_id.clone();
        self.execute_command(ImpressCommand::SelectObject { object_id });
    }

    /// Execute a command and push to undo stack
    fn execute_command(&self, cmd: ImpressCommand) {
        cmd.execute(&mut *self.model.write());
        self.undo_stack.lock().unwrap().push(cmd);
        self.redo_stack.lock().unwrap().clear();
    }

    /// Undo last command
    pub fn undo(&self) {
        if let Some(cmd) = self.undo_stack.lock().unwrap().pop() {
            cmd.undo(&mut *self.model.write());
            self.redo_stack.lock().unwrap().push(cmd);
            self.refresh_view();
        }
    }

    /// Redo last undone command
    pub fn redo(&self) {
        if let Some(cmd) = self.redo_stack.lock().unwrap().pop() {
            cmd.execute(&mut *self.model.write());
            self.undo_stack.lock().unwrap().push(cmd);
            self.refresh_view();
        }
    }

    fn refresh_view(&self) {
        if let Some(view) = self.view() {
            view.refresh_thumbnails();
            view.queue_draw();
        }
    }

    // ==================== Slide Operations ====================

    pub fn add_slide(&self, layout: SlideLayout) {
        let index = self.model.slides().len();
        let slide = Arc::new(Slide::new(layout, self.model.slide_size));
        self.execute_command(ImpressCommand::AddSlide { index, slide });
        *self.model.active_slide.write() = index;
        self.refresh_view();
    }

    pub fn insert_slide_at(&self, index: usize, layout: SlideLayout) {
        let slide = Arc::new(Slide::new(layout, self.model.slide_size));
        self.execute_command(ImpressCommand::AddSlide { index, slide });
        if *self.model.active_slide.read() >= index {
            *self.model.active_slide.write() += 1;
        }
        self.refresh_view();
    }

    pub fn duplicate_slide(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let new_slide = slide.duplicate();
            let new_index = active + 1;
            self.execute_command(ImpressCommand::AddSlide { index: new_index, slide: new_slide });
            *self.model.active_slide.write() = new_index;
            self.refresh_view();
        }
    }

    pub fn delete_slide(&self) {
        let active = *self.model.active_slide.read();
        if self.model.slides().len() <= 1 {
            return; // Don't delete last slide
        }
        if let Some(slide) = self.model.get_slide(active) {
            self.execute_command(ImpressCommand::DeleteSlide { index: active, slide: slide.clone() });
            let new_active = active.min(self.model.slides().len() - 1);
            *self.model.active_slide.write() = new_active;
            self.refresh_view();
        }
    }

    pub fn move_slide(&self, from: usize, to: usize) {
        if from == to || from >= self.model.slides().len() || to >= self.model.slides().len() {
            return;
        }
        self.execute_command(ImpressCommand::MoveSlide { from, to });
        if *self.model.active_slide.read() == from {
            *self.model.active_slide.write() = to;
        }
        self.refresh_view();
    }

    pub fn set_active_slide(&self, index: usize) {
        let current = *self.model.active_slide.read();
        if current != index && index < self.model.slides().len() {
            self.execute_command(ImpressCommand::SetActiveSlide { from: current, to: index });
            self.refresh_view();
        }
    }

    pub fn prev_slide(&self) {
        let current = *self.model.active_slide.read();
        if current > 0 {
            self.set_active_slide(current - 1);
        }
    }

    pub fn next_slide(&self) {
        let current = *self.model.active_slide.read();
        if current + 1 < self.model.slides().len() {
            self.set_active_slide(current + 1);
        }
    }

    pub fn first_slide(&self) {
        self.set_active_slide(0);
    }

    pub fn last_slide(&self) {
        let len = self.model.slides().len();
        if len > 0 {
            self.set_active_slide(len - 1);
        }
    }

    pub fn apply_layout(&self, layout: SlideLayout) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let old_slide = slide.clone();
            let new_slide = Arc::new(Slide::new(layout, slide.size));
            // Copy objects that match placeholders
            for obj in old_slide.objects_in_z_order() {
                if obj.placeholder().is_none() {
                    new_slide.add_object(obj.clone());
                }
            }
            self.execute_command(ImpressCommand::ModifySlide { index: active, old_slide, new_slide });
            self.refresh_view();
        }
    }

    pub fn set_slide_size(&self, preset: SlideSizePreset) {
        let size = preset.dimensions();
        for slide in self.model.slides() {
            slide.set_size(size);
        }
        self.model.slide_size = size;
        self.refresh_view();
    }

    // ==================== Object Operations ====================

    pub fn insert_text_box(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let obj = SlideObject::text_box(
                100.0, 100.0, 300.0, 100.0,
                "Click to edit text".to_string()
            );
            self.execute_command(ImpressCommand::AddObject { slide_index: active, object: obj });
            self.refresh_view();
        }
    }

    pub fn insert_image(&self) {
        // Would open file dialog - placeholder
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let obj = SlideObject::image(
                100.0, 100.0, 300.0, 200.0,
                "".to_string() // path
            );
            self.execute_command(ImpressCommand::AddObject { slide_index: active, object: obj });
            self.refresh_view();
        }
    }

    pub fn insert_shape(&self, shape_type: ShapeType) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let obj = SlideObject::shape(
                150.0, 150.0, 150.0, 100.0,
                shape_type
            );
            self.execute_command(ImpressCommand::AddObject { slide_index: active, object: obj });
            self.refresh_view();
        }
    }

    pub fn insert_table(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let obj = SlideObject::table(
                100.0, 100.0, 400.0, 200.0,
                3, 3
            );
            self.execute_command(ImpressCommand::AddObject { slide_index: active, object: obj });
            self.refresh_view();
        }
    }

    pub fn insert_connector(&self) {
        // Start connector creation mode
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            let obj = SlideObject::connector(
                (0.0, 0.0), (100.0, 100.0),
                None, 2.0, ConnectorStyle::Elbow
            );
            self.execute_command(ImpressCommand::AddObject { slide_index: active, object: obj });
            // Enter connector creation mode
            let mut drag = self.drag_state.lock().unwrap();
            drag.active = true;
            drag.drag_type = DragType::CreateConnector;
            drag.object_id = obj.id.clone();
            drag.initial_x = 0.0;
            drag.initial_y = 0.0;
            self.refresh_view();
        }
    }

    pub fn bring_to_front(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            if let Some(obj_id) = self.selected_object() {
                slide.bring_to_front(&obj_id);
                self.refresh_view();
            }
        }
    }

    pub fn send_to_back(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            if let Some(obj_id) = self.selected_object() {
                slide.send_to_back(&obj_id);
                self.refresh_view();
            }
        }
    }

    pub fn bring_forward(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            if let Some(obj_id) = self.selected_object() {
                slide.bring_forward(&obj_id);
                self.refresh_view();
            }
        }
    }

    pub fn send_backward(&self) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            if let Some(obj_id) = self.selected_object() {
                slide.send_backward(&obj_id);
                self.refresh_view();
            }
        }
    }

    // ==================== Zoom & Pan ====================

    pub fn zoom_in(&self) {
        if let Some(view) = self.view() {
            let new_zoom = (view.zoom * 1.2).min(5.0);
            view.set_zoom(new_zoom);
        }
    }

    pub fn zoom_out(&self) {
        if let Some(view) = self.view() {
            let new_zoom = (view.zoom / 1.2).max(0.1);
            view.set_zoom(new_zoom);
        }
    }

    pub fn zoom_reset(&self) {
        if let Some(view) = self.view() {
            view.set_zoom(1.0);
        }
    }

    pub fn set_zoom(&self, zoom: f64) {
        if let Some(view) = self.view() {
            view.set_zoom(zoom.clamp(0.1, 5.0));
        }
    }

    // ==================== Canvas Interaction ====================

    pub fn handle_canvas_click(&self, x: f64, y: f64) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            // Find object at position (reverse Z-order for topmost first)
            let objects = slide.objects_in_z_order();
            let mut found = false;
            for obj in objects.iter().rev() {
                if obj.contains_point(x, y) {
                    // Select this object
                    self.select_object(Some(obj.id.clone()));
                    found = true;
                    break;
                }
            }
            if !found {
                self.deselect_all();
            }
        }
    }

    pub fn handle_canvas_double_click(&self, x: f64, y: f64) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            for obj in slide.objects_in_z_order().iter().rev() {
                if obj.contains_point(x, y) {
                    if let SlideObject::TextBox { .. } = obj.as_ref() {
                        // Enter text edit mode
                        self.enter_text_edit(obj.id.clone());
                        break;
                    }
                }
            }
        }
    }

    pub fn deselect_all(&self) {
        self.select_object(None);
        self.refresh_view();
    }

    fn enter_text_edit(&self, object_id: String) {
        // Would show inline text editor
    }

    pub fn handle_drag_begin(&self, x: f64, y: f64) {
        let active = *self.model.active_slide.read();
        if let Some(slide) = self.model.get_slide(active) {
            // Check for resize handle
            if let Some(obj_id) = self.selected_object() {
                if let Some(obj) = slide.get_object(&obj_id) {
                    let handle = self.get_resize_handle(obj.as_ref(), x, y);
                    if handle.is_some() {
                        let mut drag = self.drag_state.lock().unwrap();
                        drag.active = true;
                        drag.drag_type = DragType::ResizeObject;
                        drag.object_id = Some(obj_id.clone());
                        drag.handle = handle;
                        drag.start_x = x;
                        drag.start_y = y;
                        drag.initial_x = obj.x();
                        drag.initial_y = obj.y();
                        drag.initial_width = obj.width();
                        drag.initial_height = obj.height();
                        drag.initial_rotation = obj.rotation();
                        return;
                    }

                    // Check rotate handle
                    if self.is_rotate_handle(obj.as_ref(), x, y) {
                        let mut drag = self.drag_state.lock().unwrap();
                        drag.active = true;
                        drag.drag_type = DragType::RotateObject;
                        drag.object_id = Some(obj_id.clone());
                        drag.start_x = x;
                        drag.start_y = y;
                        drag.initial_rotation = obj.rotation();
                        return;
                    }
                }
            }

            // Check if clicking on object to move
            for obj in slide.objects_in_z_order().iter().rev() {
                if obj.contains_point(x, y) {
                    let mut drag = self.drag_state.lock().unwrap();
                    drag.active = true;
                    drag.drag_type = DragType::MoveObject;
                    drag.object_id = Some(obj.id.clone());
                    drag.start_x = x;
                    drag.start_y = y;
                    drag.initial_x = obj.x();
                    drag.initial_y = obj.y();
                    self.select_object(obj.id.clone());
                    return;
                }
            }

            // Pan canvas
            let mut drag = self.drag_state.lock().unwrap();
            drag.active = true;
            drag.drag_type = DragType::Pan;
            drag.start_x = x;
            drag.start_y = y;
        }
    }

    pub fn handle_drag_update(&self, x: f64, y: f64) {
        let mut drag = self.drag_state.lock().unwrap();
        if !drag.active {
            return;
        }

        let dx = x - drag.start_x;
        let dy = y - drag.start_y;

        match drag.drag_type {
            DragType::Pan => {
                if let Some(view) = self.view() {
                    view.set_pan(dx, dy);
                }
            }
            DragType::MoveObject => {
                if let Some(obj_id) = &drag.object_id {
                    let active = *self.model.active_slide.read();
                    if let Some(slide) = self.model.get_slide(active) {
                        let new_x = drag.initial_x + dx;
                        let new_y = drag.initial_y + dy;
                        slide.update_object_in_place(obj_id, |obj| {
                            match obj {
                                SlideObject::TextBox { x, y, .. } => { *x = new_x; *y = new_y; }
                                SlideObject::Image { x, y, .. } => { *x = new_x; *y = new_y; }
                                SlideObject::Shape { x, y, .. } => { *x = new_x; *y = new_y; }
                                SlideObject::Table { x, y, .. } => { *x = new_x; *y = new_y; }
                                _ => {}
                            }
                        });
                    }
                }
            }
            DragType::ResizeObject => {
                if let Some(obj_id) = &drag.object_id {
                    if let Some(handle) = drag.handle {
                        let active = *self.model.active_slide.read();
                        if let Some(slide) = self.model.get_slide(active) {
                            let (new_x, new_y, new_w, new_h) = self.calculate_resize(
                                handle, dx, dy, drag.initial_x, drag.initial_y,
                                drag.initial_width, drag.initial_height, drag.initial_rotation
                            );
                            slide.set_object_bounds(obj_id, new_x, new_y, new_w, new_h);
                        }
                    }
                }
            }
            DragType::RotateObject => {
                if let Some(obj_id) = &drag.object_id {
                    let active = *self.model.active_slide.read();
                    if let Some(slide) = self.model.get_slide(active) {
                        // Get current center
                        if let Some((x, y, w, h)) = slide.get_object_bounds(obj_id) {
                            let center_x = x + w / 2.0;
                            let center_y = y + h / 2.0;
                            let angle = (y - center_y).atan2(x - center_x)
                                - (drag.start_y - center_y).atan2(drag.start_x - center_x);
                            slide.update_object_in_place(obj_id, |obj| {
                                if let SlideObject::Shape { rotation, .. } = obj {
                                    *rotation = drag.initial_rotation + angle;
                                }
                            });
                        }
                    }
                }
            }
            DragType::CreateConnector => {
                // Update connector end point
                if let Some(obj_id) = &drag.object_id {
                    let active = *self.model.active_slide.read();
                    if let Some(slide) = self.model.get_slide(active) {
                        slide.update_object_in_place(obj_id, |obj| {
                            if let SlideObject::Connector { end, .. } = obj {
                                end.x = x;
                                end.y = y;
                            }
                        });
                    }
                }
            }
            DragType::None => {}
        }
        self.refresh_view();
    }

    pub fn handle_drag_end(&self, x: f64, y: f64) {
        let mut drag = self.drag_state.lock().unwrap();
        if !drag.active {
            return;
        }

        // Finalize drag - command is already reflected in model during drag
        drag.active = false;
        drag.drag_type = DragType::None;
        drag.object_id = None;
        drag.handle = None;

        // For connector creation, finalize if connected to object
        // (Would check if end point is on another object's connection point)

        self.refresh_view();
    }

    fn select_object(&self, object_id: String) {
        // Update selection state
        // Would update property panel
        if let Some(view) = self.view() {
            // view.show_property_panel(object_id);
        }
    }

    pub fn deselect_all(&self) {
        if let Some(view) = self.view() {
            // view.hide_property_panel();
        }
    }

    fn enter_text_edit(&self, object_id: String) {
        // Would show inline text editor
    }

    fn get_resize_handle(&self, obj: &SlideObject, x: f64, y: f64) -> Option<ResizeHandle> {
        let handle_size = 8.0 / self.view().map(|v| v.zoom).unwrap_or(1.0);
        let hw = handle_size / 2.0;
        let obj_x = obj.x();
        let obj_y = obj.y();
        let obj_w = obj.width();
        let obj_h = obj.height();

        // Check corners and edges
        let corners = [
            (obj_x - hw, obj_y - hw, ResizeHandle::TopLeft),
            (obj_x + obj_w/2.0 - hw, obj_y - hw, ResizeHandle::Top),
            (obj_x + obj_w - hw, obj_y - hw, ResizeHandle::TopRight),
            (obj_x + obj_w - hw, obj_y + obj_h/2.0 - hw, ResizeHandle::Right),
            (obj_x + obj_w - hw, obj_y + obj_h - hw, ResizeHandle::BottomRight),
            (obj_x + obj_w/2.0 - hw, obj_y + obj_h - hw, ResizeHandle::Bottom),
            (obj_x - hw, obj_y + obj_h - hw, ResizeHandle::BottomLeft),
            (obj_x - hw, obj_y + obj_h/2.0 - hw, ResizeHandle::Left),
        ];

        for (cx, cy, handle) in corners {
            if x >= cx && x <= cx + handle_size && y >= cy && y <= cy + handle_size {
                return Some(handle);
            }
        }
        None
    }

    fn is_rotate_handle(&self, obj: &SlideObject, x: f64, y: f64) -> bool {
        let handle_size = 12.0 / self.view().map(|v| v.zoom).unwrap_or(1.0);
        let cx = obj.x() + obj.width() / 2.0;
        let cy = obj.y() - 30.0 / self.view().map(|v| v.zoom).unwrap_or(1.0); // Above object
        let dx = x - cx;
        let dy = y - cy;
        dx * dx + dy * dy <= handle_size * handle_size
    }

    fn calculate_resize(&self, handle: ResizeHandle, dx: f64, dy: f64,
                        init_x: f64, init_y: f64, init_w: f64, init_h: f64, rotation: f64)
                        -> (f64, f64, f64, f64) {
        // Simple resize without rotation consideration for now
        let cos_r = rotation.cos();
        let sin_r = rotation.sin();

        // Rotate drag delta to object space
        let local_dx = dx * cos_r + dy * sin_r;
        let local_dy = -dx * sin_r + dy * cos_r;

        let (new_x, new_y, new_w, new_h) = match handle {
            ResizeHandle::TopLeft => (
                init_x + local_dx, init_y + local_dy,
                init_w - local_dx, init_h - local_dy
            ),
            ResizeHandle::Top => (
                init_x, init_y + local_dy,
                init_w, init_h - local_dy
            ),
            ResizeHandle::TopRight => (
                init_x, init_y + local_dy,
                init_w + local_dx, init_h - local_dy
            ),
            ResizeHandle::Right => (
                init_x, init_y,
                init_w + local_dx, init_h
            ),
            ResizeHandle::BottomRight => (
                init_x, init_y,
                init_w + local_dx, init_h + local_dy
            ),
            ResizeHandle::Bottom => (
                init_x, init_y,
                init_w, init_h + local_dy
            ),
            ResizeHandle::BottomLeft => (
                init_x + local_dx, init_y,
                init_w - local_dx, init_h + local_dy
            ),
            ResizeHandle::Left => (
                init_x + local_dx, init_y,
                init_w - local_dx, init_h
            ),
            ResizeHandle::Rotate => (init_x, init_y, init_w, init_h), // Handled separately
        };

        // Enforce minimum size
        let min_size = 10.0;
        let final_w = new_w.max(min_size);
        let final_h = new_h.max(min_size);
        let final_x = if new_w < min_size { init_x + new_w - min_size } else { new_x };
        let final_y = if new_h < min_size { init_y + new_h - min_size } else { new_y };

        (final_x, final_y, final_w, final_h)
    }

    // ==================== Drawing ====================

    pub fn draw_slide(&self, cr: &Context, width: i32, height: i32) {
        let active = *self.model.active_slide.read();
        let model = self.model.clone();

        // Clear background
        cr.set_source_rgb(0.15, 0.15, 0.15); // Dark gray canvas background
        cr.rectangle(0.0, 0.0, width as f64, height as f64);
        cr.fill().ok();

        if let Some(slide) = model.get_slide(active) {
            // Calculate slide bounds on canvas
            let slide_w = slide.size.0;
            let slide_h = slide.size.1;
            let view = self.view();
            let zoom = view.map(|v| v.zoom).unwrap_or(1.0);
            let pan_x = view.map(|v| v.pan_x).unwrap_or(0.0);
            let pan_y = view.map(|v| v.pan_y).unwrap_or(0.0);

            // Center slide if it fits
            let scale = ((width as f64) / slide_w).min((height as f64) / slide_h) * zoom;
            let scaled_w = slide_w * scale;
            let scaled_h = slide_h * scale;
            let offset_x = (width as f64 - scaled_w) / 2.0 + pan_x;
            let offset_y = (height as f64 - scaled_h) / 2.0 + pan_y;

            // Draw slide background
            cr.save().ok();
            cr.translate(offset_x, offset_y);
            cr.scale(scale, scale);

            // Slide shadow
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.2);
            cr.rectangle(4.0, 4.0, slide_w, slide_h);
            cr.fill().ok();

            // Slide background
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.rectangle(0.0, 0.0, slide_w, slide_h);
            cr.fill().ok();

            // Slide border
            cr.set_source_rgb(0.8, 0.8, 0.8);
            cr.set_line_width(1.0);
            cr.rectangle(0.0, 0.0, slide_w, slide_h);
            cr.stroke().ok();

            // Draw all objects
            for obj in slide.objects_in_z_order() {
                Self::draw_object_on_canvas(cr, obj.as_ref(), self.view());
            }

            // Draw selection handles for selected object
            if let Some(sel_id) = self.selected_object_id() {
                if let Some(obj) = slide.get_object(&sel_id) {
                    Self::draw_selection_handles(cr, obj.as_ref(), self.view());
                }
            }

            cr.restore().ok();
        }
    }

    fn draw_object_on_canvas(cr: &Context, obj: &SlideObject, view: Option<Arc<ImpressView>>) {
        let zoom = view.map(|v| v.zoom).unwrap_or(1.0);

        match obj {
            SlideObject::TextBox { x, y, width, height, content, font_size, color, alignment, bold, italic, font_family, .. } => {
                cr.save().ok();
                cr.translate(*x, *y);

                // Background if needed
                // cr.set_source_rgb(1.0, 1.0, 1.0);
                // cr.rectangle(0.0, 0.0, *width, *height);
                // cr.fill().ok();

                // Draw text
                let layout = pangocairo::functions::create_layout(cr);
                let mut desc = pango::FontDescription::new();
                desc.set_family(font_family);
                desc.set_size((*font_size * pango::SCALE as f64) as i32);
                if *bold { desc.set_weight(pango::Weight::Bold); }
                if *italic { desc.set_style(pango::Style::Italic); }
                layout.set_font_description(Some(&desc));
                layout.set_width((*width - 8.0) * pango::SCALE as f64);
                layout.set_wrap(pango::WrapMode::WordChar);

                let align = match alignment {
                    TextAlignment::Left => pango::Alignment::Left,
                    TextAlignment::Center => pango::Alignment::Center,
                    TextAlignment::Right => pango::Alignment::Right,
                    TextAlignment::Justify => pango::Alignment::Left,
                };
                layout.set_alignment(align);
                layout.set_text(content);

                // Text color
                if let Some((r, g, b, a)) = Self::parse_color(color) {
                    cr.set_source_rgba(r, g, b, a);
                } else {
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                }

                cr.move_to(4.0, 4.0);
                pangocairo::functions::show_layout(cr, &layout);

                cr.restore().ok();
            }
            SlideObject::Shape { x, y, width, height, shape_type, fill_color, stroke_color, stroke_width, rotation } => {
                cr.save().ok();
                cr.translate(*x + *width / 2.0, *y + *height / 2.0);
                cr.rotate(*rotation);
                cr.translate(-*width / 2.0, -*height / 2.0);

                // Fill
                if let Some(fill) = fill_color {
                    if let Some((r, g, b, a)) = Self::parse_color(fill) {
                        cr.set_source_rgba(r, g, b, a);
                        Self::draw_shape_path(cr, *shape_type, 0.0, 0.0, *width, *height);
                        cr.fill_preserve().ok();
                    }
                }

                // Stroke
                if let Some(stroke) = stroke_color {
                    if let Some((r, g, b, a)) = Self::parse_color(stroke) {
                        cr.set_source_rgba(r, g, b, a);
                    }
                    cr.set_line_width(*stroke_width / zoom);
                    Self::draw_shape_path(cr, *shape_type, 0.0, 0.0, *width, *height);
                    cr.stroke().ok();
                } else if fill_color.is_none() {
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                    cr.set_line_width(1.0 / zoom);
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
                cr.set_line_width(1.0 / zoom);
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
                        cr.set_source_rgb(0.98, 0.98, 0.98);
                        cr.fill_preserve().ok();
                        cr.set_source_rgb(0.8, 0.8, 0.8);
                        cr.set_line_width(0.5 / zoom);
                        cr.stroke().ok();

                        // Draw cell text if any
                        let idx = row * cols + col;
                        if idx < cells.len() && !cells[idx].is_empty() {
                            let layout = pangocairo::functions::create_layout(cr);
                            let mut desc = pango::FontDescription::new();
                            desc.set_family("Sans");
                            desc.set_size((12.0 * pango::SCALE as f64) as i32);
                            layout.set_font_description(Some(&desc));
                            layout.set_text(&cells[idx]);
                            cr.move_to(cx + 4.0, cy + 2.0);
                            cr.set_source_rgb(0.0, 0.0, 0.0);
                            pangocairo::functions::show_layout(cr, &layout);
                        }
                    }
                }
            }
            SlideObject::Connector { start, end, stroke_color, stroke_width, style } => {
                if let Some((r, g, b, a)) = stroke_color.as_ref().and_then(|c| Self::parse_color(c)) {
                    cr.set_source_rgba(r, g, b, a);
                } else {
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                }
                cr.set_line_width(*stroke_width / zoom);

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

                // Draw arrowhead at end
                let angle = (end.y - start.y).atan2(end.x - start.x);
                let arrow_size = 10.0 / zoom;
                cr.move_to(end.x, end.y);
                cr.line_to(
                    end.x - arrow_size * (angle + 0.5).cos(),
                    end.y - arrow_size * (angle + 0.5).sin()
                );
                cr.move_to(end.x, end.y);
                cr.line_to(
                    end.x - arrow_size * (angle - 0.5).cos(),
                    end.y - arrow_size * (angle - 0.5).sin()
                );
                cr.stroke().ok();
            }
        }
    }

    fn draw_selection_handles(cr: &Context, obj: &SlideObject, view: Option<Arc<ImpressView>>) {
        let zoom = view.map(|v| v.zoom).unwrap_or(1.0);
        let handle_size = 8.0 / zoom;
        let hw = handle_size / 2.0;
        let x = obj.x();
        let y = obj.y();
        let w = obj.width();
        let h = obj.height();
        let rotation = obj.rotation();

        cr.save().ok();
        cr.translate(x + w/2.0, y + h/2.0);
        cr.rotate(rotation);
        cr.translate(-w/2.0, -h/2.0);

        // Draw handles
        cr.set_source_rgb(0.2, 0.6, 1.0); // Blue handles
        let handles = [
            (-hw, -hw), (w/2.0 - hw, -hw), (w - hw, -hw),
            (w - hw, h/2.0 - hw), (w - hw, h - hw),
            (w/2.0 - hw, h - hw), (-hw, h - hw), (-hw, h/2.0 - hw),
        ];
        for (hx, hy) in handles {
            cr.rectangle(hx, hy, handle_size, handle_size);
            cr.fill().ok();
        }

        // Rotate handle
        let rot_y = -30.0 / zoom;
        cr.arc(0.0, rot_y, 6.0 / zoom, 0.0, 2.0 * std::f64::consts::PI);
        cr.fill().ok();

        cr.restore().ok();
    }

    fn draw_shape_path(cr: &Context, shape_type: ShapeType, x: f64, y: f64, width: f64, height: f64) {
        // Same as in view.rs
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

    // ==================== Presentation Mode ====================

    pub fn start_presentation(&self) {
        // Would open fullscreen presentation window
        // For now just select first slide
        self.first_slide();
    }

    pub fn start_presentation_from_current(&self) {
        // Would open fullscreen from current slide
    }

    /// Export presentation to PDF
    pub fn export_pdf(&self, output_path: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
        export_impress_to_pdf(self.model.clone(), output_path)
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)
    }

    // ==================== Document trait implementation ====================

    pub fn save(&self, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        self.model.save(path)
    }

    pub fn load(&self, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        self.model.load(path)?;
        self.refresh_view();
        Ok(())
    }

    pub fn is_modified(&self) -> bool {
        self.model.is_modified()
    }

    pub fn document_type(&self) -> DocumentType {
        DocumentType::Impress
    }
}