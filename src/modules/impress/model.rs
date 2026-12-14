use crate::core::{Document, DocumentType};
use parking_lot::RwLock;
use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

/// Slide object types
#[derive(Debug, Clone, PartialEq)]
pub enum SlideObject {
    TextBox {
        id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        content: String,
        font_size: f64,
        font_family: String,
        bold: bool,
        italic: bool,
        color: String,
        alignment: TextAlignment,
    },
    Image {
        id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        path: PathBuf,
        // For embedded images
        data: Option<Vec<u8>>,
        mime_type: Option<String>,
    },
    Shape {
        id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        shape_type: ShapeType,
        fill_color: Option<String>,
        stroke_color: Option<String>,
        stroke_width: f64,
        rotation: f64,
    },
    Table {
        id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        rows: u32,
        cols: u32,
        cells: Vec<Vec<TableCell>>,
    },
    Connector {
        id: String,
        start: ConnectorPoint,
        end: ConnectorPoint,
        stroke_color: String,
        stroke_width: f64,
        style: ConnectorStyle,
    },
}

impl SlideObject {
    /// Get object ID
    pub fn id(&self) -> &str {
        match self {
            SlideObject::TextBox { id, .. } => id,
            SlideObject::Image { id, .. } => id,
            SlideObject::Shape { id, .. } => id,
            SlideObject::Table { id, .. } => id,
            SlideObject::Connector { id, .. } => id,
        }
    }

    /// Get X position
    pub fn x(&self) -> f64 {
        match self {
            SlideObject::TextBox { x, .. } => *x,
            SlideObject::Image { x, .. } => *x,
            SlideObject::Shape { x, .. } => *x,
            SlideObject::Table { x, .. } => *x,
            SlideObject::Connector { start, .. } => start.x,
        }
    }

    /// Get Y position
    pub fn y(&self) -> f64 {
        match self {
            SlideObject::TextBox { y, .. } => *y,
            SlideObject::Image { y, .. } => *y,
            SlideObject::Shape { y, .. } => *y,
            SlideObject::Table { y, .. } => *y,
            SlideObject::Connector { start, .. } => start.y,
        }
    }

    /// Get width
    pub fn width(&self) -> f64 {
        match self {
            SlideObject::TextBox { width, .. } => *width,
            SlideObject::Image { width, .. } => *width,
            SlideObject::Shape { width, .. } => *width,
            SlideObject::Table { width, .. } => *width,
            SlideObject::Connector { start, end, .. } => (end.x - start.x).abs(),
        }
    }

    /// Get height
    pub fn height(&self) -> f64 {
        match self {
            SlideObject::TextBox { height, .. } => *height,
            SlideObject::Image { height, .. } => *height,
            SlideObject::Shape { height, .. } => *height,
            SlideObject::Table { height, .. } => *height,
            SlideObject::Connector { start, end, .. } => (end.y - start.y).abs(),
        }
    }

    /// Get rotation (only for Shape)
    pub fn rotation(&self) -> f64 {
        match self {
            SlideObject::Shape { rotation, .. } => *rotation,
            _ => 0.0,
        }
    }

    /// Set position
    pub fn set_position(&mut self, x: f64, y: f64) {
        match self {
            SlideObject::TextBox { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Image { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Shape { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Table { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Connector { start, .. } => { start.x = x; start.y = y; }
        }
    }

    /// Set bounds (position and size)
    pub fn set_bounds(&mut self, x: f64, y: f64, width: f64, height: f64) {
        match self {
            SlideObject::TextBox { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Image { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Shape { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Table { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Connector { start, end, .. } => { start.x = x; start.y = y; end.x = x + width; end.y = y + height; }
        }
    }

    /// Set rotation (only for Shape)
    pub fn set_rotation(&mut self, rotation: f64) {
        if let SlideObject::Shape { rotation: ref mut r, .. } = self {
            *r = rotation;
        }
    }

    /// Check if point is inside object bounds (simple AABB)
    pub fn contains_point(&self, px: f64, py: f64) -> bool {
        match self {
            SlideObject::TextBox { x, y, width, height, .. } |
            SlideObject::Image { x, y, width, height, .. } |
            SlideObject::Shape { x, y, width, height, .. } |
            SlideObject::Table { x, y, width, height, .. } => {
                px >= *x && px <= *x + *width && py >= *y && py <= *y + *height
            }
            SlideObject::Connector { start, end, .. } => {
                // Check distance to line segment
                let dx = end.x - start.x;
                let dy = end.y - start.y;
                let len_sq = dx * dx + dy * dy;
                if len_sq == 0.0 {
                    return (px - start.x).hypot(py - start.y) < 5.0;
                }
                let t = ((px - start.x) * dx + (py - start.y) * dy) / len_sq;
                let t = t.clamp(0.0, 1.0);
                let closest_x = start.x + t * dx;
                let closest_y = start.y + t * dy;
                (px - closest_x).hypot(py - closest_y) < 5.0
            }
        }
    }

    /// Get placeholder type if this object is a placeholder
    pub fn placeholder(&self) -> Option<String> {
        // Would need to track this separately
        None
    }

    /// Create a new text box
    pub fn text_box(x: f64, y: f64, width: f64, height: f64, content: String) -> Self {
        Self::TextBox {
            id: Uuid::new_v4().to_string(),
            x,
            y,
            width,
            height,
            content,
            font_size: 18.0,
            font_family: "Calibri".to_string(),
            bold: false,
            italic: false,
            color: "#000000".to_string(),
            alignment: TextAlignment::Left,
        }
    }

    /// Create a new image object
    pub fn image(x: f64, y: f64, width: f64, height: f64, path: String) -> Self {
        Self::Image {
            id: Uuid::new_v4().to_string(),
            x,
            y,
            width,
            height,
            path: PathBuf::from(path),
            data: None,
            mime_type: None,
        }
    }

    /// Create a new shape
    pub fn shape(x: f64, y: f64, width: f64, height: f64, shape_type: ShapeType) -> Self {
        Self::Shape {
            id: Uuid::new_v4().to_string(),
            x,
            y,
            width,
            height,
            shape_type,
            fill_color: Some("#4472C4".to_string()),
            stroke_color: Some("#000000".to_string()),
            stroke_width: 1.0,
            rotation: 0.0,
        }
    }

    /// Create a new table
    pub fn table(x: f64, y: f64, width: f64, height: f64, rows: u32, cols: u32) -> Self {
        let cell_w = width / cols as f64;
        let cell_h = height / rows as f64;
        let mut cells = Vec::new();
        for _ in 0..rows {
            let mut row = Vec::new();
            for _ in 0..cols {
                row.push(TableCell::default());
            }
            cells.push(row);
        }
        Self::Table {
            id: Uuid::new_v4().to_string(),
            x,
            y,
            width,
            height,
            rows,
            cols,
            cells,
        }
    }

    /// Create a new connector
    pub fn connector(
        start: (f64, f64),
        end: (f64, f64),
        stroke_color: Option<String>,
        stroke_width: f64,
        style: ConnectorStyle,
    ) -> Self {
        Self::Connector {
            id: Uuid::new_v4().to_string(),
            start: ConnectorPoint {
                x: start.0,
                y: start.1,
                attached_object: None,
                attachment_side: AttachmentSide::Auto,
            },
            end: ConnectorPoint {
                x: end.0,
                y: end.1,
                attached_object: None,
                attachment_side: AttachmentSide::Auto,
            },
            stroke_color: stroke_color.unwrap_or("#000000".to_string()),
            stroke_width,
            style,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlignment {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeType {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Line,
    Arrow,
    Triangle,
    Diamond,
    Star,
    Hexagon,
    Cloud,
    TextBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectorStyle {
    Straight,
    Elbow,
    Curved,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConnectorPoint {
    pub x: f64,
    pub y: f64,
    pub attached_object: Option<String>, // object ID if attached
    pub attachment_side: AttachmentSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentSide {
    Auto,
    Top,
    Bottom,
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, Default)]
pub struct TableCell {
    pub text: String,
    pub font_size: f64,
    pub bold: bool,
    pub italic: bool,
    pub color: String,
    pub bg_color: Option<String>,
    pub alignment: TextAlignment,
    pub colspan: u32,
    pub rowspan: u32,
}

/// Single slide
#[derive(Debug)]
pub struct Slide {
    id: String,
    objects: RwLock<Vec<SlideObject>>,
    background: RwLock<SlideBackground>,
    notes: RwLock<String>,
    layout: RwLock<SlideLayout>,
    // Z-order (front to back)
    z_order: RwLock<Vec<String>>, // object IDs
    // Master slide reference
    master_slide: RwLock<Option<String>>,
    // Transition
    transition: RwLock<SlideTransition>,
}

#[derive(Debug, Clone, Default)]
pub struct SlideBackground {
    pub color: Option<String>,
    pub image: Option<PathBuf>,
    pub image_data: Option<Vec<u8>>,
    pub gradient: Option<Gradient>,
    pub pattern: Option<PatternFill>,
}

#[derive(Debug, Clone)]
pub struct Gradient {
    pub stops: Vec<GradientStop>,
    pub angle: f64,
    pub gradient_type: GradientType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientType {
    Linear,
    Radial,
}

#[derive(Debug, Clone)]
pub struct GradientStop {
    pub color: String,
    pub position: f64, // 0.0 to 1.0
}

#[derive(Debug, Clone)]
pub struct PatternFill {
    pub pattern_type: PatternType,
    pub foreground: String,
    pub background: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternType {
    Solid,
    HorizontalStripe,
    VerticalStripe,
    DiagonalStripe,
    Crosshatch,
    Dots,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlideLayout {
    #[default]
    Blank,
    Title,
    TitleContent,
    TwoContent,
    Comparison,
    TitleOnly,
    SectionHeader,
    TwoColumns,
    PictureWithCaption,
}

#[derive(Debug, Clone, Default)]
pub struct SlideTransition {
    pub transition_type: TransitionType,
    pub duration: f64, // seconds
    pub direction: TransitionDirection,
    pub sound: Option<PathBuf>,
    pub advance_on_click: bool,
    pub advance_after: Option<f64>, // seconds
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionType {
    #[default]
    None,
    Fade,
    Push,
    Wipe,
    Split,
    Cut,
    Dissolve,
    Wheel,
    Zoom,
    Random,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionDirection {
    #[default]
    Left,
    Right,
    Up,
    Down,
    Horizontal,
    Vertical,
    Diagonal,
}

impl Slide {
    pub fn new(id: String) -> Self {
        Self {
            id,
            objects: RwLock::new(Vec::new()),
            background: RwLock::new(SlideBackground::default()),
            notes: RwLock::new(String::new()),
            layout: RwLock::new(SlideLayout::Blank),
            z_order: RwLock::new(Vec::new()),
            master_slide: RwLock::new(None),
            transition: RwLock::new(SlideTransition::default()),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn objects(&self) -> Vec<SlideObject> {
        self.objects.read().clone()
    }

    pub fn add_object(&self, object: SlideObject) {
        let id = match &object {
            SlideObject::TextBox { id, .. } => id.clone(),
            SlideObject::Image { id, .. } => id.clone(),
            SlideObject::Shape { id, .. } => id.clone(),
            SlideObject::Table { id, .. } => id.clone(),
            SlideObject::Connector { id, .. } => id.clone(),
        };
        self.objects.write().push(object);
        self.z_order.write().push(id);
    }

    pub fn remove_object(&self, object_id: &str) -> bool {
        let mut objects = self.objects.write();
        let len = objects.len();
        objects.retain(|o| match o {
            SlideObject::TextBox { id, .. } => id != object_id,
            SlideObject::Image { id, .. } => id != object_id,
            SlideObject::Shape { id, .. } => id != object_id,
            SlideObject::Table { id, .. } => id != object_id,
            SlideObject::Connector { id, .. } => id != object_id,
        });
        if objects.len() < len {
            self.z_order.write().retain(|id| id != object_id);
            true
        } else {
            false
        }
    }

    pub fn get_object(&self, object_id: &str) -> Option<SlideObject> {
        self.objects.read().iter().find(|o| match o {
            SlideObject::TextBox { id, .. } => id == object_id,
            SlideObject::Image { id, .. } => id == object_id,
            SlideObject::Shape { id, .. } => id == object_id,
            SlideObject::Table { id, .. } => id == object_id,
            SlideObject::Connector { id, .. } => id == object_id,
        }).cloned()
    }

    pub fn update_object<F>(&self, object_id: &str, f: F) -> bool
    where
        F: FnOnce(&mut SlideObject),
    {
        let mut objects = self.objects.write();
        for obj in objects.iter_mut() {
            let matches = match obj {
                SlideObject::TextBox { id, .. } => id == object_id,
                SlideObject::Image { id, .. } => id == object_id,
                SlideObject::Shape { id, .. } => id == object_id,
                SlideObject::Table { id, .. } => id == object_id,
                SlideObject::Connector { id, .. } => id == object_id,
            };
            if matches {
                f(obj);
                return true;
            }
        }
        false
    }

    pub fn set_object_position(&self, object_id: &str, x: f64, y: f64) -> bool {
        self.update_object(object_id, |obj| match obj {
            SlideObject::TextBox { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Image { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Shape { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Table { x: ref mut ox, y: ref mut oy, .. } => { *ox = x; *oy = y; }
            SlideObject::Connector { .. } => {} // Connectors have start/end points
        })
    }

    pub fn set_object_size(&self, object_id: &str, width: f64, height: f64) -> bool {
        self.update_object(object_id, |obj| match obj {
            SlideObject::TextBox { width: ref mut w, height: ref mut h, .. } => { *w = width; *h = height; }
            SlideObject::Image { width: ref mut w, height: ref mut h, .. } => { *w = width; *h = height; }
            SlideObject::Shape { width: ref mut w, height: ref mut h, .. } => { *w = width; *h = height; }
            SlideObject::Table { width: ref mut w, height: ref mut h, .. } => { *w = width; *h = height; }
            SlideObject::Connector { .. } => {}
        })
    }

    pub fn set_object_rotation(&self, object_id: &str, rotation: f64) -> bool {
        self.update_object(object_id, |obj| match obj {
            SlideObject::Shape { rotation: ref mut r, .. } => *r = rotation,
            SlideObject::Image { .. } => {}, // Could add rotation to image
            SlideObject::TextBox { .. } => {},
            _ => {}
        })
    }

    /// Move object in Z-order (0 = back, len-1 = front)
    pub fn set_z_order(&self, object_id: &str, index: usize) {
        let mut z_order = self.z_order.write();
        z_order.retain(|id| id != object_id);
        let idx = index.min(z_order.len());
        z_order.insert(idx, object_id.to_string());
    }

    pub fn bring_to_front(&self, object_id: &str) {
        let mut z_order = self.z_order.write();
        z_order.retain(|id| id != object_id);
        z_order.push(object_id.to_string());
    }

    pub fn send_to_back(&self, object_id: &str) {
        let mut z_order = self.z_order.write();
        z_order.retain(|id| id != object_id);
        z_order.insert(0, object_id.to_string());
    }

    pub fn z_order(&self) -> Vec<String> {
        self.z_order.read().clone()
    }

    pub fn objects_in_z_order(&self) -> Vec<SlideObject> {
        let z_order = self.z_order.read();
        let objects = self.objects.read();
        let mut result = Vec::new();
        for id in z_order.iter() {
            if let Some(obj) = objects.iter().find(|o| match o {
                SlideObject::TextBox { id: oid, .. } => oid == id,
                SlideObject::Image { id: oid, .. } => oid == id,
                SlideObject::Shape { id: oid, .. } => oid == id,
                SlideObject::Table { id: oid, .. } => oid == id,
                SlideObject::Connector { id: oid, .. } => oid == id,
            }) {
                result.push(obj.clone());
            }
        }
        result
    }

    pub fn background(&self) -> SlideBackground {
        self.background.read().clone()
    }

    pub fn set_background(&self, background: SlideBackground) {
        *self.background.write() = background;
    }

    pub fn notes(&self) -> String {
        self.notes.read().clone()
    }

    pub fn set_notes(&self, notes: String) {
        *self.notes.write() = notes;
    }

    pub fn layout(&self) -> SlideLayout {
        *self.layout.read()
    }

    pub fn set_layout(&self, layout: SlideLayout) {
        *self.layout.write() = layout;
    }

    pub fn transition(&self) -> SlideTransition {
        self.transition.read().clone()
    }

    pub fn set_transition(&self, transition: SlideTransition) {
        *self.transition.write() = transition;
    }

    pub fn master_slide(&self) -> Option<String> {
        self.master_slide.read().clone()
    }

    pub fn set_master_slide(&self, master_id: Option<String>) {
        *self.master_slide.write() = master_id;
    }

    /// Get bounding box of all objects
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let objects = self.objects.read();
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for obj in objects.iter() {
            let (x, y, w, h) = match obj {
                SlideObject::TextBox { x, y, width, height, .. } => (*x, *y, *width, *height),
                SlideObject::Image { x, y, width, height, .. } => (*x, *y, *width, *height),
                SlideObject::Shape { x, y, width, height, .. } => (*x, *y, *width, *height),
                SlideObject::Table { x, y, width, height, .. } => (*x, *y, *width, *height),
                SlideObject::Connector { start, end, .. } => {
                    let min_x = start.x.min(end.x);
                    let min_y = start.y.min(end.y);
                    let max_x = start.x.max(end.x);
                    let max_y = start.y.max(end.y);
                    (min_x, min_y, max_x - min_x, max_y - min_y)
                }
            };
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + w);
            max_y = max_y.max(y + h);
        }

        if min_x.is_infinite() {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            (min_x, min_y, max_x - min_x, max_y - min_y)
        }
    }

    /// Get mutable object reference for direct manipulation
    pub fn get_object_mut(&self, object_id: &str) -> Option<SlideObject> {
        self.objects.write().iter_mut().find(|o| match o {
            SlideObject::TextBox { id, .. } => id == object_id,
            SlideObject::Image { id, .. } => id == object_id,
            SlideObject::Shape { id, .. } => id == object_id,
            SlideObject::Table { id, .. } => id == object_id,
            SlideObject::Connector { id, .. } => id == object_id,
        }).cloned()
    }

    /// Update object in place (for drag operations)
    pub fn update_object_in_place<F>(&self, object_id: &str, f: F) -> bool
    where
        F: FnOnce(&mut SlideObject),
    {
        let mut objects = self.objects.write();
        for obj in objects.iter_mut() {
            let matches = match obj {
                SlideObject::TextBox { id, .. } => id == object_id,
                SlideObject::Image { id, .. } => id == object_id,
                SlideObject::Shape { id, .. } => id == object_id,
                SlideObject::Table { id, .. } => id == object_id,
                SlideObject::Connector { id, .. } => id == object_id,
            };
            if matches {
                f(obj);
                return true;
            }
        }
        false
    }

    /// Get object position
    pub fn object_x(&self, object_id: &str) -> Option<f64> {
        self.objects.read().iter().find_map(|o| match o {
            SlideObject::TextBox { id, x, .. } if id == object_id => Some(*x),
            SlideObject::Image { id, x, .. } if id == object_id => Some(*x),
            SlideObject::Shape { id, x, .. } if id == object_id => Some(*x),
            SlideObject::Table { id, x, .. } if id == object_id => Some(*x),
            _ => None,
        })
    }

    pub fn object_y(&self, object_id: &str) -> Option<f64> {
        self.objects.read().iter().find_map(|o| match o {
            SlideObject::TextBox { id, y, .. } if id == object_id => Some(*y),
            SlideObject::Image { id, y, .. } if id == object_id => Some(*y),
            SlideObject::Shape { id, y, .. } if id == object_id => Some(*y),
            SlideObject::Table { id, y, .. } if id == object_id => Some(*y),
            _ => None,
        })
    }

    /// Get object size
    pub fn object_width(&self, object_id: &str) -> Option<f64> {
        self.objects.read().iter().find_map(|o| match o {
            SlideObject::TextBox { id, width, .. } if id == object_id => Some(*width),
            SlideObject::Image { id, width, .. } if id == object_id => Some(*width),
            SlideObject::Shape { id, width, .. } if id == object_id => Some(*width),
            SlideObject::Table { id, width, .. } if id == object_id => Some(*width),
            _ => None,
        })
    }

    pub fn object_height(&self, object_id: &str) -> Option<f64> {
        self.objects.read().iter().find_map(|o| match o {
            SlideObject::TextBox { id, height, .. } if id == object_id => Some(*height),
            SlideObject::Image { id, height, .. } if id == object_id => Some(*height),
            SlideObject::Shape { id, height, .. } if id == object_id => Some(*height),
            SlideObject::Table { id, height, .. } if id == object_id => Some(*height),
            _ => None,
        })
    }

    /// Get object rotation
    pub fn object_rotation(&self, object_id: &str) -> Option<f64> {
        self.objects.read().iter().find_map(|o| match o {
            SlideObject::Shape { id, rotation, .. } if id == object_id => Some(*rotation),
            _ => None,
        })
    }

    /// Set object position and size at once
    pub fn set_object_bounds(&self, object_id: &str, x: f64, y: f64, width: f64, height: f64) -> bool {
        self.update_object_in_place(object_id, |obj| match obj {
            SlideObject::TextBox { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Image { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Shape { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            SlideObject::Table { x: ref mut ox, y: ref mut oy, width: ref mut w, height: ref mut h, .. } => { *ox = x; *oy = y; *w = width; *h = height; }
            _ => {}
        })
    }

    /// Check if point is inside object bounds
    pub fn object_contains_point(&self, object_id: &str, px: f64, py: f64) -> bool {
        if let Some((x, y, w, h)) = self.get_object_bounds(object_id) {
            px >= x && px <= x + w && py >= y && py <= y + h
        } else {
            false
        }
    }

    /// Get object bounds
    fn get_object_bounds(&self, object_id: &str) -> Option<(f64, f64, f64, f64)> {
        self.objects.read().iter().find_map(|o| match o {
            SlideObject::TextBox { id, x, y, width, height, .. } if id == object_id => Some((*x, *y, *width, *height)),
            SlideObject::Image { id, x, y, width, height, .. } if id == object_id => Some((*x, *y, *width, *height)),
            SlideObject::Shape { id, x, y, width, height, .. } if id == object_id => Some((*x, *y, *width, *height)),
            SlideObject::Table { id, x, y, width, height, .. } if id == object_id => Some((*x, *y, *width, *height)),
            _ => None,
        })
    }

    /// Bring object forward one step
    pub fn bring_forward(&self, object_id: &str) {
        let mut z_order = self.z_order.write();
        if let Some(pos) = z_order.iter().position(|id| id == object_id) {
            if pos + 1 < z_order.len() {
                z_order.swap(pos, pos + 1);
            }
        }
    }

    /// Send object backward one step
    pub fn send_backward(&self, object_id: &str) {
        let mut z_order = self.z_order.write();
        if let Some(pos) = z_order.iter().position(|id| id == object_id) {
            if pos > 0 {
                z_order.swap(pos, pos - 1);
            }
        }
    }

    /// Create a duplicate of this slide
    pub fn duplicate(&self) -> Arc<Slide> {
        let new_slide = Arc::new(Slide::new(uuid::Uuid::new_v4().to_string()));
        // Copy all objects
        for obj in self.objects() {
            new_slide.add_object(obj);
        }
        new_slide.set_layout(self.layout());
        new_slide.set_background(self.background());
        new_slide.set_notes(self.notes());
        new_slide.set_transition(self.transition());
        new_slide
    }
}

/// Master slide for consistent formatting
#[derive(Debug)]
pub struct MasterSlide {
    id: String,
    name: String,
    background: SlideBackground,
    objects: RwLock<Vec<SlideObject>>, // Placeholders, headers, footers
    layouts: RwLock<Vec<LayoutDefinition>>,
}

#[derive(Debug, Clone)]
pub struct LayoutDefinition {
    pub name: String,
    pub placeholders: Vec<Placeholder>,
}

#[derive(Debug, Clone)]
pub struct Placeholder {
    pub placeholder_type: PlaceholderType,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceholderType {
    Title,
    Body,
    Picture,
    Chart,
    Table,
    Media,
    ClipArt,
    Diagram,
    Date,
    Footer,
    Header,
    SlideNumber,
    Custom(String),
}

impl MasterSlide {
    pub fn new(id: String, name: String) -> Self {
        Self {
            id,
            name,
            background: SlideBackground::default(),
            objects: RwLock::new(Vec::new()),
            layouts: RwLock::new(Vec::new()),
        }
    }
}

/// Presentation model
#[derive(Debug)]
pub struct ImpressModel {
    slides: RwLock<Vec<Arc<Slide>>>,
    master_slides: RwLock<Vec<Arc<MasterSlide>>>,
    active_slide: RwLock<usize>,
    path: RwLock<Option<PathBuf>>,
    title: RwLock<String>,
    modified: RwLock<bool>,
    slide_size: RwLock<(f64, f64)>, // width, height in points (default 16:9)
    default_font: RwLock<String>,
    theme: RwLock<PresentationTheme>,
}

#[derive(Debug, Clone)]
pub struct PresentationTheme {
    pub name: String,
    pub colors: ThemeColors,
    pub fonts: ThemeFonts,
    pub effects: ThemeEffects,
}

#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub dark1: String,
    pub light1: String,
    pub dark2: String,
    pub light2: String,
    pub accent1: String,
    pub accent2: String,
    pub accent3: String,
    pub accent4: String,
    pub accent5: String,
    pub accent6: String,
    pub hyperlink: String,
    pub followed_hyperlink: String,
}

#[derive(Debug, Clone)]
pub struct ThemeFonts {
    pub major_latin: String,
    pub minor_latin: String,
    pub major_east_asian: String,
    pub minor_east_asian: String,
    pub major_complex: String,
    pub minor_complex: String,
}

#[derive(Debug, Clone)]
pub struct ThemeEffects {
    pub line_style: String,
    pub fill_style: String,
    pub effect_style: String,
}

impl Default for PresentationTheme {
    fn default() -> Self {
        Self {
            name: "Office".to_string(),
            colors: ThemeColors {
                dark1: "#1A1A1A".to_string(),
                light1: "#FFFFFF".to_string(),
                dark2: "#444444".to_string(),
                light2: "#F2F2F2".to_string(),
                accent1: "#4472C4".to_string(),
                accent2: "#ED7D31".to_string(),
                accent3: "#A5A5A5".to_string(),
                accent4: "#FFC000".to_string(),
                accent5: "#5B9BD5".to_string(),
                accent6: "#70AD47".to_string(),
                hyperlink: "#0563C1".to_string(),
                followed_hyperlink: "#954F72".to_string(),
            },
            fonts: ThemeFonts {
                major_latin: "Calibri Light".to_string(),
                minor_latin: "Calibri".to_string(),
                major_east_asian: "".to_string(),
                minor_east_asian: "".to_string(),
                major_complex: "".to_string(),
                minor_complex: "".to_string(),
            },
            effects: ThemeEffects {
                line_style: "".to_string(),
                fill_style: "".to_string(),
                effect_style: "".to_string(),
            },
        }
    }
}

impl ImpressModel {
    pub fn new() -> Self {
        let slide = Arc::new(Slide::new(Uuid::new_v4().to_string()));
        let master = Arc::new(MasterSlide::new(Uuid::new_v4().to_string(), "Default".to_string()));
        Self {
            slides: RwLock::new(vec![slide]),
            master_slides: RwLock::new(vec![master]),
            active_slide: RwLock::new(0),
            path: RwLock::new(None),
            title: RwLock::new("Untitled".to_string()),
            modified: RwLock::new(false),
            slide_size: RwLock::new((960.0, 540.0)), // 16:9 in points (13.333" x 7.5")
            default_font: RwLock::new("Calibri".to_string()),
            theme: RwLock::new(PresentationTheme::default()),
        }
    }

    pub fn from_file(path: &PathBuf) -> Result<Self, anyhow::Error> {
        // TODO: Implement ODP/PPTX parsing
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();

        let mut model = Self::new();
        *model.path.write() = Some(path.clone());
        *model.title.write() = title;
        Ok(model)
    }

    pub fn slides(&self) -> Vec<Arc<Slide>> {
        self.slides.read().clone()
    }

    pub fn slide_count(&self) -> usize {
        self.slides.read().len()
    }

    pub fn active_slide(&self) -> Arc<Slide> {
        let idx = *self.active_slide.read();
        self.slides.read()[idx].clone()
    }

    pub fn set_active_slide(&self, index: usize) {
        if index < self.slides.read().len() {
            *self.active_slide.write() = index;
        }
    }

    /// Get slide by index
    pub fn get_slide(&self, index: usize) -> Option<Arc<Slide>> {
        self.slides.read().get(index).cloned()
    }

    /// Get mutable slides reference (for controller operations)
    pub fn slides_mut(&self) -> Vec<Arc<Slide>> {
        self.slides.read().clone()
    }

    pub fn add_slide(&self, layout: SlideLayout) -> usize {
        let slide = Arc::new(Slide::new(Uuid::new_v4().to_string()));
        slide.set_layout(layout);
        let mut slides = self.slides.write();
        slides.push(slide);
        slides.len() - 1
    }

    pub fn insert_slide(&self, index: usize, layout: SlideLayout) -> usize {
        let slide = Arc::new(Slide::new(Uuid::new_v4().to_string()));
        slide.set_layout(layout);
        let mut slides = self.slides.write();
        let idx = index.min(slides.len());
        slides.insert(idx, slide);
        idx
    }

    pub fn remove_slide(&self, index: usize) -> bool {
        let mut slides = self.slides.write();
        if slides.len() > 1 && index < slides.len() {
            slides.remove(index);
            if *self.active_slide.read() >= slides.len() {
                *self.active_slide.write() = slides.len() - 1;
            }
            true
        } else {
            false
        }
    }

    pub fn move_slide(&self, from: usize, to: usize) {
        let mut slides = self.slides.write();
        if from < slides.len() && to < slides.len() {
            let slide = slides.remove(from);
            slides.insert(to, slide);
            // Update active slide if needed
            let mut active = self.active_slide.write();
            if *active == from {
                *active = to;
            } else if from < *active && to >= *active {
                *active -= 1;
            } else if from > *active && to <= *active {
                *active += 1;
            }
        }
    }

    pub fn duplicate_slide(&self, index: usize) -> Option<usize> {
        let slides = self.slides.read();
        if index >= slides.len() { return None; }
        let source = &slides[index];

        let new_slide = Arc::new(Slide::new(Uuid::new_v4().to_string()));
        // Copy objects
        for obj in source.objects() {
            new_slide.add_object(obj);
        }
        new_slide.set_layout(source.layout());
        new_slide.set_background(source.background());
        new_slide.set_notes(source.notes());
        new_slide.set_transition(source.transition());

        drop(slides);
        let mut slides = self.slides.write();
        slides.insert(index + 1, new_slide);
        Some(index + 1)
    }

    pub fn master_slides(&self) -> Vec<Arc<MasterSlide>> {
        self.master_slides.read().clone()
    }

    pub fn add_master_slide(&self, name: String) -> Arc<MasterSlide> {
        let master = Arc::new(MasterSlide::new(Uuid::new_v4().to_string(), name));
        self.master_slides.write().push(master.clone());
        master
    }

    pub fn slide_size(&self) -> (f64, f64) {
        *self.slide_size.read()
    }

    pub fn set_slide_size(&self, width: f64, height: f64) {
        *self.slide_size.write() = (width, height);
    }

    pub fn set_slide_size_preset(&self, preset: SlideSizePreset) {
        let (w, h) = match preset {
            SlideSizePreset::Widescreen16x9 => (960.0, 540.0),   // 13.333" x 7.5"
            SlideSizePreset::Standard4x3 => (720.0, 540.0),       // 10" x 7.5"
            SlideSizePreset::Widescreen16x10 => (960.0, 600.0),   // 13.333" x 8.333"
            SlideSizePreset::Letter => (612.0, 792.0),            // 8.5" x 11"
            SlideSizePreset::A4 => (595.0, 842.0),                // 210mm x 297mm
            SlideSizePreset::Custom(w, h) => (w, h),
        };
        self.set_slide_size(w, h);
    }

    pub fn default_font(&self) -> String {
        self.default_font.read().clone()
    }

    pub fn set_default_font(&self, font: String) {
        *self.default_font.write() = font;
    }

    pub fn theme(&self) -> PresentationTheme {
        self.theme.read().clone()
    }

    pub fn set_theme(&self, theme: PresentationTheme) {
        *self.theme.write() = theme;
    }

    /// Export to PDF (placeholder - would use cairo to render each slide)
    pub fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        // TODO: Implement PDF export using cairo
        Err(anyhow::anyhow!("PDF export not implemented"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideSizePreset {
    Widescreen16x9,
    Standard4x3,
    Widescreen16x10,
    Letter,
    A4,
    Custom(f64, f64),
}

impl Default for ImpressModel {
    fn default() -> Self {
        Self::new()
    }
}

impl Document for ImpressModel {
    fn title(&self) -> String {
        self.title.read().clone()
    }

    fn document_type(&self) -> DocumentType {
        DocumentType::Impress
    }

    fn path(&self) -> Option<PathBuf> {
        self.path.read().clone()
    }

    fn set_path(&mut self, path: PathBuf) {
        *self.path.write() = Some(path.clone());
        *self.title.write() = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();
    }

    fn is_modified(&self) -> bool {
        *self.modified.read()
    }

    fn save(&mut self) -> Result<(), anyhow::Error> {
        if let Some(path) = self.path.read().clone() {
            *self.modified.write() = false;
            Ok(())
        } else {
            Err(anyhow::anyhow!("No path set for document"))
        }
    }

    fn save_as(&mut self, path: PathBuf) -> Result<(), anyhow::Error> {
        self.set_path(path);
        *self.modified.write() = false;
        Ok(())
    }

    fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        self.export_pdf(path)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}