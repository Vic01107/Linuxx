pub mod model;
pub mod view;
pub mod controller;

pub use model::{
    ImpressModel, Slide, SlideObject, SlideLayout, SlideBackground, ShapeType, TextAlignment,
    SlideSizePreset, ConnectorStyle, SlideTransition, TransitionType, PlaceholderType,
    ConnectorPoint, AttachmentSide, TableCell,
};
pub use view::ImpressView;
pub use controller::ImpressController;