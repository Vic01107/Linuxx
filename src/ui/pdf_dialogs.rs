use crate::app::view::AppView;
use crate::modules::pdf::model::{PdfModel, PdfAnnotationType};
use crate::modules::pdf::controller::PdfController;
use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Orientation, ScrolledWindow, Dialog, Button, Label, Entry, SpinButton, Adjustment,
    ComboBoxText, CheckButton, ListView, SingleSelection, SignalListItemFactory, ListItem,
    GridView, SelectionModel, DropTarget, DragSource, DragIcon, Image, Separator, Frame,
    FileDialog, FileChooserNative, ResponseType, Window, ToastOverlay,
};
use glib::clone;
use std::path::PathBuf;
use std::sync::Arc;
use std::cell::RefCell;
use std::rc::Rc;

/// Page item for drag-and-drop reordering
#[derive(Debug, Clone)]
struct PageItem {
    index: u32,
    label: String,
    thumbnail_data: Option<Vec<u8>>, // Base64 encoded thumbnail
}

/// Base dialog with common functionality
struct BaseDialog {
    dialog: adw::Dialog,
    pdf_model: Arc<PdfModel>,
    app_view: Arc<AppView>,
}

impl BaseDialog {
    fn new(
        title: &str,
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
    ) -> Self {
        let dialog = adw::Dialog::new();
        dialog.set_title(Some(title));
        dialog.set_modal(true);
        dialog.set_hide_on_close(true);
        dialog.add_button("_Cancel", "cancel");

        Self {
            dialog,
            pdf_model,
            app_view,
        }
    }

    fn present(&self, parent: &Window) {
        self.dialog.present(Some(parent));
    }

    fn connect_close<F: FnOnce() + 'static>(&self, callback: F) {
        self.dialog.connect_response(move |dialog, response| {
            if response == "cancel" || response == "close" {
                callback();
            }
            dialog.close();
        });
    }
}

/// Dialog for reordering pages with drag-and-drop thumbnails
pub struct PageReorderDialog {
    base: BaseDialog,
    grid_view: GridView,
    pages: Rc<RefCell<Vec<PageItem>>>,
}

impl PageReorderDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Reorder Pages", pdf_model.clone(), app_view.clone());

        // Initialize pages with thumbnails
        let pages = Rc::new(RefCell::new(Self::create_page_items(total, &pdf_model)));

        // Create grid view for thumbnails
        let factory = SignalListItemFactory::new();
        let pages_clone = pages.clone();
        factory.connect_setup(move |_, list_item| {
            let item = PageThumbnailItem::new();
            list_item.set_child(Some(&item.widget()));
            item.bind(list_item);
        });

        factory.connect_bind(move |_, list_item| {
            if let Some(item) = list_item.item().and_then(|o| o.downcast_ref::<glib::Object>()) {
                if let Some(page_item) = item.property::<PageItem>("page-item").ok() {
                    if let Some(widget) = list_item.child() {
                        if let Some(thumb_widget) = widget.downcast_ref::<PageThumbnailItem>() {
                            thumb_widget.update(&page_item);
                        }
                    }
                }
            }
        });

        let selection_model = SingleSelection::new(gio::ListStore::new(PageItem::static_type()));
        let grid_view = GridView::new(Some(selection_model.clone()), Some(factory));
        grid_view.set_max_columns(5);
        grid_view.set_min_columns(3);
        grid_view.add_css_class("page-thumbnail-grid");

        // Enable drag and drop
        let drag_source = DragSource::new();
        drag_source.set_actions(gdk4::DragAction::MOVE);
        drag_source.connect_prepare(clone!(@strong pages => move |_, x, y| {
            if let Some(item) = Self::get_item_at(&pages, x as i32, y as i32) {
                let content = gdk4::ContentProvider::for_value(&item.index.to_value());
                let icon = DragIcon::new();
                let icon_widget = PageThumbnailItem::new();
                icon_widget.update(&item);
                icon.set_child(Some(&icon_widget.widget()));
                Some((content, icon))
            } else {
                None
            }
        }));
        grid_view.add_controller(drag_source);

        let drop_target = DropTarget::new(u32::static_type(), gdk4::DragAction::MOVE);
        drop_target.connect_drop(clone!(@strong pages, @strong selection_model => move |_, value, x, y| {
            if let Some(target_idx) = value.get::<u32>().ok() {
                Self::reorder_pages(&pages, &selection_model, target_idx);
                true
            } else {
                false
            }
        }));
        grid_view.add_controller(drop_target);

        // Add to dialog
        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&grid_view));
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        scrolled.set_min_content_height(300);
        scrolled.set_min_content_width(400);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let instruction = Label::new(Some("Drag and drop pages to reorder. Click Apply to save changes."));
        instruction.add_css_class("dim-label");
        instruction.set_wrap(true);
        instruction.set_xalign(0.0);
        content_box.append(&instruction);
        content_box.append(&scrolled);

        // Buttons
        let apply_btn = Button::builder()
            .label("_Apply")
            .use_underline(true)
            .css_classes(vec!["suggested-action".into()])
            .build();
        base.dialog.add_action_widget(&apply_btn, "apply");

        base.dialog.set_child(Some(&content_box));

        // Populate grid
        Self::populate_grid(&pages, &selection_model);

        let dialog = Self {
            base,
            grid_view,
            pages,
        };

        // Connect apply button
        dialog.base.dialog.connect_response(clone!(@strong controller, @strong dialog => move |d, response| {
            if response == "apply" {
                let pages = dialog.pages.borrow();
                let new_order: Vec<u32> = pages.iter().map(|p| p.index).collect();
                if let Err(e) = controller.reorder_pages(new_order) {
                    dialog.base.app_view.show_error(&format!("Failed to reorder pages: {}", e));
                } else {
                    dialog.base.app_view.show_toast("Pages reordered successfully");
                }
            }
            d.close();
        }));

        dialog
    }

    fn create_page_items(total: u32, pdf_model: &PdfModel) -> Vec<PageItem> {
        (0..total).map(|i| {
            PageItem {
                index: i,
                label: format!("Page {}", i + 1),
                thumbnail_data: Self::generate_thumbnail(pdf_model, i),
            }
        }).collect()
    }

    fn generate_thumbnail(_pdf_model: &PdfModel, _page: u32) -> Option<Vec<u8>> {
        // TODO: Generate actual thumbnails from PDF pages using pdfium or WebKit
        // For now, return None to use placeholder
        None
    }

    fn get_item_at(pages: &Rc<RefCell<Vec<PageItem>>>, _x: i32, _y: i32) -> Option<PageItem> {
        // In a real implementation, this would use hit testing
        // For now, return first item as placeholder
        pages.borrow().first().cloned()
    }

    fn reorder_pages(
        pages: &Rc<RefCell<Vec<PageItem>>>,
        selection_model: &SingleSelection,
        target_idx: u32,
    ) {
        let mut pages_mut = pages.borrow_mut();
        if let Some(dragged_item) = selection_model.selected_item() {
            if let Ok(dragged_idx) = dragged_item.property::<u32>("index") {
                let dragged_idx = dragged_idx as usize;
                let target_idx = target_idx as usize;

                if dragged_idx != target_idx {
                    let item = pages_mut.remove(dragged_idx);
                    pages_mut.insert(target_idx, item);

                    // Update indices
                    for (i, item) in pages_mut.iter_mut().enumerate() {
                        item.index = i as u32;
                        item.label = format!("Page {}", i + 1);
                    }

                    // Refresh the list model
                    Self::refresh_model(pages, selection_model);
                }
            }
        }
    }

    fn populate_grid(pages: &Rc<RefCell<Vec<PageItem>>>, selection_model: &SingleSelection) {
        let list_store = gio::ListStore::new(PageItem::static_type());
        for page in pages.borrow().iter() {
            let obj = glib::Object::new::<PageItem>(&[("index", page.index), ("label", &page.label)]);
            list_store.append(&obj);
        }
        selection_model.set_model(Some(&list_store));
    }

    fn refresh_model(pages: &Rc<RefCell<Vec<PageItem>>>, selection_model: &SingleSelection) {
        let list_store = gio::ListStore::new(PageItem::static_type());
        for page in pages.borrow().iter() {
            let obj = glib::Object::new::<PageItem>(&[("index", page.index), ("label", &page.label)]);
            list_store.append(&obj);
        }
        selection_model.set_model(Some(&list_store));
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

/// Widget for displaying a page thumbnail
struct PageThumbnailItem {
    widget: GtkBox,
    image: Image,
    label: Label,
}

impl PageThumbnailItem {
    fn new() -> Self {
        let widget = GtkBox::new(Orientation::Vertical, 4);
        widget.add_css_class("page-thumbnail-item");
        widget.set_halign(gtk4::Align::Center);
        widget.set_valign(gtk4::Align::Center);

        let image = Image::new();
        image.set_pixel_size(120);
        image.set_icon_name("document-symbolic");
        image.add_css_class("page-thumbnail-image");

        let label = Label::new(None);
        label.add_css_class("page-thumbnail-label");
        label.set_xalign(0.5);

        widget.append(&image);
        widget.append(&label);

        Self { widget, image, label }
    }

    fn widget(&self) -> &GtkBox {
        &self.widget
    }

    fn update(&self, page_item: &PageItem) {
        self.label.set_text(&page_item.label);
        if let Some(thumb_data) = &page_item.thumbnail_data {
            // TODO: Load thumbnail from base64 data
            // self.image.set_from_bytes(...)
        }
    }
}

/// Dialog for moving a single page to a new position
pub struct MovePageDialog {
    base: BaseDialog,
    from_spin: SpinButton,
    to_spin: SpinButton,
}

impl MovePageDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Move Page", pdf_model.clone(), app_view.clone());

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        // From page
        let from_box = GtkBox::new(Orientation::Horizontal, 6);
        from_box.append(&Label::new(Some("Move page:")));

        let from_adj = Adjustment::new(1.0, 1.0, total as f64, 1.0, 5.0, 0.0);
        let from_spin = SpinButton::new(Some(&from_adj), 1.0, 0);
        from_spin.set_width_chars(6);
        from_box.append(&from_spin);
        from_box.append(&Label::new(Some(&format!("(1-{})", total))));

        // To position
        let to_box = GtkBox::new(Orientation::Horizontal, 6);
        to_box.append(&Label::new(Some("To position:")));

        let to_adj = Adjustment::new(1.0, 1.0, total as f64, 1.0, 5.0, 0.0);
        let to_spin = SpinButton::new(Some(&to_adj), 1.0, 0);
        to_spin.set_width_chars(6);
        to_box.append(&to_spin);
        to_box.append(&Label::new(Some(&format!("(1-{})", total))));

        content_box.append(&from_box);
        content_box.append(&to_box);

        let hint = Label::new(Some("Page will be inserted at the specified position, shifting other pages."));
        hint.add_css_class("dim-label");
        hint.set_wrap(true);
        hint.set_xalign(0.0);
        content_box.append(&hint);

        base.dialog.add_button("_Move", "move");
        base.dialog.set_child(Some(&content_box));

        let dialog = Self { base, from_spin, to_spin };

        dialog.base.dialog.connect_response(clone!(@strong controller => move |d, response| {
            if response == "move" {
                let from = dialog.from_spin.value_as_int() as u32 - 1;
                let to = dialog.to_spin.value_as_int() as u32 - 1;
                if from != to {
                    if let Err(e) = controller.move_page(from, to) {
                        dialog.base.app_view.show_error(&format!("Failed to move page: {}", e));
                    } else {
                        dialog.base.app_view.show_toast("Page moved successfully");
                    }
                }
            }
            d.close();
        }));

        dialog
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

/// Dialog for deleting multiple pages
pub struct DeletePagesDialog {
    base: BaseDialog,
    list_view: ListView,
    pages: Rc<RefCell<Vec<PageItem>>>,
}

impl DeletePagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Delete Pages", pdf_model.clone(), app_view.clone());

        let pages = Rc::new(RefCell::new(Self::create_page_items(total, &pdf_model)));

        // Create list view with checkboxes
        let factory = SignalListItemFactory::new();
        let pages_clone = pages.clone();
        factory.connect_setup(move |_, list_item| {
            let item = DeletePageRow::new();
            list_item.set_child(Some(&item.widget()));
        });

        factory.connect_bind(move |_, list_item| {
            if let Some(item) = list_item.item().and_then(|o| o.downcast_ref::<glib::Object>()) {
                if let Ok(page_item) = item.property::<PageItem>("page-item") {
                    if let Some(widget) = list_item.child() {
                        if let Some(row) = widget.downcast_ref::<DeletePageRow>() {
                            row.update(&page_item);
                        }
                    }
                }
            }
        });

        let selection_model = SingleSelection::new(gio::ListStore::new(PageItem::static_type()));
        let list_view = ListView::new(Some(selection_model.clone()), Some(factory));
        list_view.set_vexpand(true);
        list_view.add_css_class("page-delete-list");

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&list_view));
        scrolled.set_min_content_height(250);
        scrolled.set_min_content_width(350);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let instruction = Label::new(Some("Select pages to delete (cannot delete all pages):"));
        instruction.add_css_class("dim-label");
        instruction.set_wrap(true);
        instruction.set_xalign(0.0);
        content_box.append(&instruction);
        content_box.append(&scrolled);

        // Select all / none buttons
        let button_box = GtkBox::new(Orientation::Horizontal, 6);
        let select_all = Button::builder().label("Select All").build();
        let select_none = Button::builder().label("Select None").build();
        button_box.append(&select_all);
        button_box.append(&select_none);
        content_box.append(&button_box);

        base.dialog.add_button("_Delete", "delete");
        base.dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        base.dialog.set_child(Some(&content_box));

        let dialog = Self { base, list_view, pages };

        // Select all/none handlers
        select_all.connect_clicked(clone!(@strong pages, @strong selection_model => move |_| {
            // TODO: Implement select all
        }));

        select_none.connect_clicked(clone!(@strong pages, @strong selection_model => move |_| {
            // TODO: Implement select none
        }));

        dialog.base.dialog.connect_response(clone!(@strong controller, @strong pages => move |d, response| {
            if response == "delete" {
                let pages_borrow = pages.borrow();
                let selected_indices: Vec<u32> = pages_borrow.iter()
                    .filter(|p| p.index == u32::MAX) // Marked for deletion
                    .map(|p| p.index)
                    .collect();

                if !selected_indices.is_empty() && selected_indices.len() < pages_borrow.len() {
                    if let Err(e) = controller.delete_pages(&selected_indices) {
                        dialog.base.app_view.show_error(&format!("Failed to delete pages: {}", e));
                    } else {
                        dialog.base.app_view.show_toast("Pages deleted successfully");
                    }
                } else if selected_indices.len() >= pages_borrow.len() {
                    dialog.base.app_view.show_error("Cannot delete all pages");
                }
            }
            d.close();
        }));

        dialog
    }

    fn create_page_items(total: u32, pdf_model: &PdfModel) -> Vec<PageItem> {
        (0..total).map(|i| {
            PageItem {
                index: i,
                label: format!("Page {}", i + 1),
                thumbnail_data: None,
            }
        }).collect()
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

/// Row widget for delete pages dialog
struct DeletePageRow {
    widget: GtkBox,
    check: CheckButton,
    label: Label,
    image: Image,
}

impl DeletePageRow {
    fn new() -> Self {
        let widget = GtkBox::new(Orientation::Horizontal, 12);
        widget.add_css_class("page-delete-row");

        let check = CheckButton::new();

        let image = Image::new();
        image.set_pixel_size(48);
        image.set_icon_name("document-symbolic");

        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_hexpand(true);

        widget.append(&check);
        widget.append(&image);
        widget.append(&label);

        Self { widget, check, label, image }
    }

    fn widget(&self) -> &GtkBox {
        &self.widget
    }

    fn update(&self, page_item: &PageItem) {
        self.label.set_text(&page_item.label);
        // Store index in check button for later retrieval
        self.check.set_data("page-index", page_item.index);
    }
}

/// Dialog for rotating pages
pub struct RotatePagesDialog {
    base: BaseDialog,
    pages_list: ListView,
    rotation_combo: ComboBoxText,
    pages: Rc<RefCell<Vec<PageItem>>>,
}

impl RotatePagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Rotate Pages", pdf_model.clone(), app_view.clone());

        let pages = Rc::new(RefCell::new(Self::create_page_items(total, &pdf_model)));

        // Create list view
        let factory = SignalListItemFactory::new();
        factory.connect_setup(move |_, list_item| {
            let item = RotatePageRow::new();
            list_item.set_child(Some(&item.widget()));
        });

        factory.connect_bind(move |_, list_item| {
            if let Some(item) = list_item.item().and_then(|o| o.downcast_ref::<glib::Object>()) {
                if let Ok(page_item) = item.property::<PageItem>("page-item") {
                    if let Some(widget) = list_item.child() {
                        if let Some(row) = widget.downcast_ref::<RotatePageRow>() {
                            row.update(&page_item);
                        }
                    }
                }
            }
        });

        let selection_model = SingleSelection::new(gio::ListStore::new(PageItem::static_type()));
        let pages_list = ListView::new(Some(selection_model.clone()), Some(factory));
        pages_list.set_vexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&pages_list));
        scrolled.set_min_content_height(200);
        scrolled.set_min_content_width(350);

        // Rotation selector
        let rotation_box = GtkBox::new(Orientation::Horizontal, 6);
        rotation_box.append(&Label::new(Some("Rotation:")));

        let rotation_combo = ComboBoxText::new();
        rotation_combo.append_text("90° Clockwise");
        rotation_combo.append_text("180°");
        rotation_combo.append_text("90° Counter-clockwise");
        rotation_combo.set_active_id(Some("0"));
        rotation_box.append(&rotation_combo);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let instruction = Label::new(Some("Select pages to rotate:"));
        instruction.add_css_class("dim-label");
        instruction.set_wrap(true);
        instruction.set_xalign(0.0);
        content_box.append(&instruction);
        content_box.append(&scrolled);
        content_box.append(&rotation_box);

        base.dialog.add_button("_Rotate", "rotate");
        base.dialog.set_child(Some(&content_box));

        let dialog = Self { base, pages_list, rotation_combo, pages };

        dialog.base.dialog.connect_response(clone!(@strong controller, @strong pages, @strong dialog => move |d, response| {
            if response == "rotate" {
                let pages_borrow = pages.borrow();
                let selected: Vec<u32> = pages_borrow.iter()
                    .filter(|p| p.index == u32::MAX) // Marked for rotation
                    .map(|p| p.index)
                    .collect();

                if !selected.is_empty() {
                    let rotation = match dialog.rotation_combo.active_id().as_deref() {
                        Some("0") => 90,
                        Some("1") => 180,
                        Some("2") => 270,
                        _ => 90,
                    };

                    if let Err(e) = controller.rotate_pages(&selected, rotation) {
                        dialog.base.app_view.show_error(&format!("Failed to rotate pages: {}", e));
                    } else {
                        dialog.base.app_view.show_toast("Pages rotated successfully");
                    }
                }
            }
            d.close();
        }));

        dialog
    }

    fn create_page_items(total: u32, pdf_model: &PdfModel) -> Vec<PageItem> {
        (0..total).map(|i| {
            PageItem {
                index: i,
                label: format!("Page {}", i + 1),
                thumbnail_data: None,
            }
        }).collect()
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

/// Row widget for rotate pages dialog
struct RotatePageRow {
    widget: GtkBox,
    check: CheckButton,
    label: Label,
    image: Image,
}

impl RotatePageRow {
    fn new() -> Self {
        let widget = GtkBox::new(Orientation::Horizontal, 12);
        widget.add_css_class("page-rotate-row");

        let check = CheckButton::new();

        let image = Image::new();
        image.set_pixel_size(48);
        image.set_icon_name("document-symbolic");

        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_hexpand(true);

        widget.append(&check);
        widget.append(&image);
        widget.append(&label);

        Self { widget, check, label, image }
    }

    fn widget(&self) -> &GtkBox {
        &self.widget
    }

    fn update(&self, page_item: &PageItem) {
        self.label.set_text(&page_item.label);
        self.check.set_data("page-index", page_item.index);
    }
}

/// Dialog for inserting a blank page
pub struct InsertBlankPageDialog {
    base: BaseDialog,
    position_spin: SpinButton,
}

impl InsertBlankPageDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Insert Blank Page", pdf_model.clone(), app_view.clone());

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let pos_box = GtkBox::new(Orientation::Horizontal, 6);
        pos_box.append(&Label::new(Some("Insert at position:")));

        let adj = Adjustment::new(1.0, 1.0, (total + 1) as f64, 1.0, 5.0, 0.0);
        let position_spin = SpinButton::new(Some(&adj), 1.0, 0);
        position_spin.set_width_chars(6);
        pos_box.append(&position_spin);
        pos_box.append(&Label::new(Some(&format!("(1-{})", total + 1))));

        let hint = Label::new(Some("The new blank page will be inserted at the specified position, shifting subsequent pages."));
        hint.add_css_class("dim-label");
        hint.set_wrap(true);
        hint.set_xalign(0.0);
        content_box.append(&pos_box);
        content_box.append(&hint);

        base.dialog.add_button("_Insert", "insert");
        base.dialog.set_child(Some(&content_box));

        let dialog = Self { base, position_spin };

        dialog.base.dialog.connect_response(clone!(@strong controller => move |d, response| {
            if response == "insert" {
                let at = dialog.position_spin.value_as_int() as u32 - 1;
                if let Err(e) = controller.insert_blank_page(at) {
                    dialog.base.app_view.show_error(&format!("Failed to insert blank page: {}", e));
                } else {
                    dialog.base.app_view.show_toast("Blank page inserted successfully");
                }
            }
            d.close();
        }));

        dialog
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

/// Dialog for extracting pages to a new PDF
pub struct ExtractPagesDialog {
    base: BaseDialog,
    pages_list: ListView,
    output_entry: Entry,
    pages: Rc<RefCell<Vec<PageItem>>>,
}

impl ExtractPagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Extract Pages", pdf_model.clone(), app_view.clone());

        let pages = Rc::new(RefCell::new(Self::create_page_items(total, &pdf_model)));

        // Create list view
        let factory = SignalListItemFactory::new();
        factory.connect_setup(move |_, list_item| {
            let item = ExtractPageRow::new();
            list_item.set_child(Some(&item.widget()));
        });

        factory.connect_bind(move |_, list_item| {
            if let Some(item) = list_list_item.item().and_then(|o| o.downcast_ref::<glib::Object>()) {
                if let Ok(page_item) = item.property::<PageItem>("page-item") {
                    if let Some(widget) = list_item.child() {
                        if let Some(row) = widget.downcast_ref::<ExtractPageRow>() {
                            row.update(&page_item);
                        }
                    }
                }
            }
        });

        let selection_model = SingleSelection::new(gio::ListStore::new(PageItem::static_type()));
        let pages_list = ListView::new(Some(selection_model.clone()), Some(factory));
        pages_list.set_vexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&pages_list));
        scrolled.set_min_content_height(200);
        scrolled.set_min_content_width(400);

        // Output file chooser
        let output_box = GtkBox::new(Orientation::Horizontal, 6);
        output_box.append(&Label::new(Some("Output file:")));

        let output_entry = Entry::new();
        output_entry.set_placeholder_text(Some("Select output PDF file..."));
        output_entry.set_hexpand(true);
        output_box.append(&output_entry);

        let browse_btn = Button::builder()
            .label("Browse...")
            .build();
        output_box.append(&browse_btn);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let instruction = Label::new(Some("Select pages to extract:"));
        instruction.add_css_class("dim-label");
        instruction.set_wrap(true);
        instruction.set_xalign(0.0);
        content_box.append(&instruction);
        content_box.append(&scrolled);
        content_box.append(&output_box);

        base.dialog.add_button("_Extract", "extract");
        base.dialog.set_child(Some(&content_box));

        let dialog = Self { base, pages_list, output_entry, pages };

        // Browse button handler
        browse_btn.connect_clicked(clone!(@strong dialog => move |_| {
            let file_dialog = FileDialog::new();
            file_dialog.set_title(Some("Save Extracted Pages As"));
            file_dialog.set_default_filter(&gtk4::FileFilter::new_for_mime_type("application/pdf"));
            file_dialog.save(Some(dialog.base.app_view.window().downcast_ref().unwrap()), None, clone!(@strong dialog => move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        dialog.output_entry.set_text(&path.to_string_lossy());
                    }
                }
            }));
        }));

        dialog.base.dialog.connect_response(clone!(@strong controller, @strong pages, @strong dialog => move |d, response| {
            if response == "extract" {
                let pages_borrow = pages.borrow();
                let selected: Vec<u32> = pages_borrow.iter()
                    .filter(|p| p.index == u32::MAX) // Marked for extraction
                    .map(|p| p.index)
                    .collect();

                let output_path = PathBuf::from(dialog.output_entry.text().to_string());

                if !selected.is_empty() && !output_path.as_os_str().is_empty() {
                    if let Err(e) = controller.extract_pages(&selected, &output_path) {
                        dialog.base.app_view.show_error(&format!("Failed to extract pages: {}", e));
                    } else {
                        dialog.base.app_view.show_toast("Pages extracted successfully");
                    }
                } else if selected.is_empty() {
                    dialog.base.app_view.show_error("No pages selected");
                } else {
                    dialog.base.app_view.show_error("Please select an output file");
                }
            }
            d.close();
        }));

        dialog
    }

    fn create_page_items(total: u32, pdf_model: &PdfModel) -> Vec<PageItem> {
        (0..total).map(|i| {
            PageItem {
                index: i,
                label: format!("Page {}", i + 1),
                thumbnail_data: None,
            }
        }).collect()
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

/// Row widget for extract pages dialog
struct ExtractPageRow {
    widget: GtkBox,
    check: CheckButton,
    label: Label,
    image: Image,
}

impl ExtractPageRow {
    fn new() -> Self {
        let widget = GtkBox::new(Orientation::Horizontal, 12);
        widget.add_css_class("page-extract-row");

        let check = CheckButton::new();

        let image = Image::new();
        image.set_pixel_size(48);
        image.set_icon_name("document-symbolic");

        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_hexpand(true);

        widget.append(&check);
        widget.append(&image);
        widget.append(&label);

        Self { widget, check, label, image }
    }

    fn widget(&self) -> &GtkBox {
        &self.widget
    }

    fn update(&self, page_item: &PageItem) {
        self.label.set_text(&page_item.label);
        self.check.set_data("page-index", page_item.index);
    }
}

/// Dialog for splitting PDF into multiple files
pub struct SplitPdfDialog {
    base: BaseDialog,
    split_mode_combo: ComboBoxText,
    pages_per_file_spin: SpinButton,
    ranges_text: gtk4::TextView,
    output_dir_entry: Entry,
}

impl SplitPdfDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        app_view: Arc<AppView>,
        controller: Arc<PdfController>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = BaseDialog::new("Split PDF", pdf_model.clone(), app_view.clone());

        // Split mode selector
        let mode_box = GtkBox::new(Orientation::Horizontal, 6);
        mode_box.append(&Label::new(Some("Split by:")));

        let split_mode_combo = ComboBoxText::new();
        split_mode_combo.append_text("Every N pages");
        split_mode_combo.append_text("Custom page ranges");
        split_mode_combo.set_active_id(Some("0"));
        mode_box.append(&split_mode_combo);

        // Pages per file
        let pages_box = GtkBox::new(Orientation::Horizontal, 6);
        pages_box.append(&Label::new(Some("Pages per file:")));
        let pages_adj = Adjustment::new(1.0, 1.0, total as f64, 1.0, 5.0, 0.0);
        let pages_per_file_spin = SpinButton::new(Some(&pages_adj), 1.0, 0);
        pages_per_file_spin.set_width_chars(6);
        pages_box.append(&pages_per_file_spin);

        // Custom ranges
        let ranges_label = Label::new(Some("Custom ranges (one per line, format: start-end):"));
        ranges_label.set_xalign(0.0);
        ranges_label.add_css_class("dim-label");

        let ranges_text = gtk4::TextView::new();
        ranges_text.set_wrap_mode(gtk4::WrapMode::Word);
        ranges_text.set_placeholder_text(Some("1-5\n6-10\n11-15"));
        let ranges_scrolled = ScrolledWindow::new();
        ranges_scrolled.set_child(Some(&ranges_text));
        ranges_scrolled.set_min_content_height(100);

        // Output directory
        let dir_box = GtkBox::new(Orientation::Horizontal, 6);
        dir_box.append(&Label::new(Some("Output directory:")));

        let output_dir_entry = Entry::new();
        output_dir_entry.set_placeholder_text(Some("Select output directory..."));
        output_dir_entry.set_hexpand(true);
        dir_box.append(&output_dir_entry);

        let browse_btn = Button::builder()
            .label("Browse...")
            .build();
        dir_box.append(&browse_btn);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        content_box.append(&mode_box);
        content_box.append(&pages_box);
        content_box.append(&Separator::new());
        content_box.append(&ranges_label);
        content_box.append(&ranges_scrolled);
        content_box.append(&Separator::new());
        content_box.append(&dir_box);

        base.dialog.add_button("_Split", "split");
        base.dialog.set_child(Some(&content_box));

        let dialog = Self {
            base,
            split_mode_combo,
            pages_per_file_spin,
            ranges_text,
            output_dir_entry
        };

        // Browse button handler
        browse_btn.connect_clicked(clone!(@strong dialog => move |_| {
            let file_dialog = FileDialog::new();
            file_dialog.set_title(Some("Select Output Directory"));
            file_dialog.select_folder(Some(dialog.base.app_view.window().downcast_ref().unwrap()), None, clone!(@strong dialog => move |result| {
                if let Ok(folder) = result {
                    if let Some(path) = folder.path() {
                        dialog.output_dir_entry.set_text(&path.to_string_lossy());
                    }
                }
            }));
        }));

        dialog.base.dialog.connect_response(clone!(@strong controller, @strong dialog => move |d, response| {
            if response == "split" {
                let total = dialog.base.pdf_model.total_pages();
                let output_dir = PathBuf::from(dialog.output_dir_entry.text().to_string());

                if output_dir.as_os_str().is_empty() {
                    dialog.base.app_view.show_error("Please select an output directory");
                    return;
                }

                let ranges = if dialog.split_mode_combo.active_id().as_deref() == Some("0") {
                    // Every N pages
                    let n = dialog.pages_per_file_spin.value_as_int() as u32;
                    let mut ranges = Vec::new();
                    let mut start = 0;
                    while start < total {
                        let end = (start + n).min(total) - 1;
                        ranges.push((start, end));
                        start += n;
                    }
                    ranges
                } else {
                    // Custom ranges
                    let buffer = dialog.ranges_text.buffer();
                    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
                    text.lines()
                        .filter_map(|line| {
                            let parts: Vec<&str> = line.split('-').collect();
                            if parts.len() == 2 {
                                let start = parts[0].trim().parse::<u32>().ok()?;
                                let end = parts[1].trim().parse::<u32>().ok()?;
                                if start > 0 && end >= start && end <= total {
                                    Some((start - 1, end - 1))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        })
                        .collect()
                };

                if ranges.is_empty() {
                    dialog.base.app_view.show_error("No valid page ranges specified");
                } else if let Err(e) = controller.split_pdf(&ranges, &output_dir) {
                    dialog.base.app_view.show_error(&format!("Failed to split PDF: {}", e));
                } else {
                    dialog.base.app_view.show_toast(&format!("PDF split into {} files", ranges.len()));
                }
            }
            d.close();
        }));

        dialog
    }

    pub fn present(&self, parent: &Window) {
        self.base.present(parent);
    }
}

impl glib::ObjectSubclass for PageItem {
    const NAME: &'static str = "PageItem";
    type Type = glib::Object;
    type ParentType = glib::Object;
}

impl glib::ObjectImpl for PageItem {
    fn properties() -> &'static [glib::ParamSpec] {
        use once_cell::sync::Lazy;
        static PROPS: Lazy<Vec<glib::ParamSpec>> = Lazy::new(|| {
            vec![
                glib::ParamSpecUInt::new("index", "Index", "Page index", 0, u32::MAX, 0, glib::ParamFlags::READWRITE),
                glib::ParamSpecString::new("label", "Label", "Page label", None, glib::ParamFlags::READWRITE),
            ]
        });
        &PROPS
    }

    fn set_property(&self, _id: usize, _value: &glib::Value, _pspec: &glib::ParamSpec) {
        // Not needed for this simple type
    }

    fn property(&self, _id: usize, _pspec: &glib::ParamSpec) -> glib::Value {
        glib::Value::from(0u32)
    }
}

impl Default for PageItem {
    fn default() -> Self {
        Self {
            index: 0,
            label: String::new(),
            thumbnail_data: None,
        }
    }
}

// Register the type
impl PageItem {
    fn static_type() -> glib::Type {
        glib::Type::from_name("PageItem").unwrap_or_else(|| {
            glib::Type::register::<PageItem>()
        })
    }
}