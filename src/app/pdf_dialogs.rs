//! PDF Dialog Components
//!
//! Dialogs for PDF page reorganization and conversion operations.

use crate::app::view::AppView;
use crate::modules::pdf::conversion::{ConversionFormat, ConversionOptions, PageRange};
use crate::modules::pdf::controller::PdfController;
use crate::modules::pdf::model::PdfModel;
use adw::prelude::*;
use adw::{Dialog, PreferencesPage, PreferencesGroup, ActionRow, EntryRow, SpinRow, ComboRow, SwitchRow};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Orientation, ListBox, ListBoxRow, Label, Button, ScrolledWindow,
    FileDialog, FileChooserNative, ResponseType, SelectionMode, DragSource, DropTarget,
    gdk::ContentProvider, gdk::DragAction, gio::ListStore,
};
use std::path::PathBuf;
use std::sync::Arc;
use glib::{clone, Object};

/// Base dialog for PDF operations
struct PdfOperationDialog {
    dialog: Dialog,
    pdf_model: Arc<PdfModel>,
    pdf_controller: Arc<PdfController>,
    app_view: Arc<AppView>,
}

impl PdfOperationDialog {
    fn new(
        title: &str,
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let dialog = Dialog::new();
        dialog.set_title(Some(title));
        dialog.set_transient_for(Some(app_view.window()));
        dialog.set_modal(true);
        dialog.set_default_widget(&Button::with_label("Cancel"));

        Self {
            dialog,
            pdf_model,
            pdf_controller,
            app_view,
        }
    }

    fn present(&self) {
        self.dialog.present();
    }

    fn close(&self) {
        self.dialog.close();
    }
}

/// Page item for drag-and-drop reordering
#[derive(Clone, Debug)]
struct PageItem {
    index: u32,
    label: String,
}

impl PageItem {
    fn new(index: u32, total: u32) -> Self {
        Self {
            index,
            label: format!("Page {}", index + 1),
        }
    }
}

glib::wrapper! {
    pub struct PageItemObject(ObjectSubclass<PageItemObjectImpl>);
}

impl PageItemObject {
    pub fn new(index: u32, total: u32) -> Self {
        Object::builder()
            .property("index", index)
            .property("label", format!("Page {}", index + 1))
            .build()
    }
}

mod page_item_object {
    use super::*;
    use glib::subclass::prelude::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct PageItemObjectImpl {
        index: RefCell<u32>,
        label: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PageItemObjectImpl {
        const NAME: &'static str = "PageItemObject";
        type Type = super::PageItemObject;
        type ParentType = glib::Object;
    }

    impl ObjectImpl for PageItemObjectImpl {
        fn properties() -> &'static [glib::ParamSpec] {
            use once_cell::sync::Lazy;
            static PROPERTIES: Lazy<Vec<glib::ParamSpec>> = Lazy::new(|| {
                vec![
                    glib::ParamSpecUInt::new("index", "Index", "Page index", 0, u32::MAX, 0, glib::ParamFlags::READWRITE),
                    glib::ParamSpecString::new("label", "Label", "Page label", None, glib::ParamFlags::READWRITE),
                ]
            });
            &PROPERTIES
        }

        fn set_property(&self, _id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "index" => self.index.replace(value.get().unwrap()),
                "label" => self.label.replace(value.get().unwrap()),
                _ => unimplemented!(),
            }
        }

        fn property(&self, _id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "index" => self.index.borrow().to_value(),
                "label" => self.label.borrow().to_value(),
                _ => unimplemented!(),
            }
        }
    }
}

/// Page Reorder Dialog with drag-and-drop thumbnails
pub struct PageReorderDialog {
    base: PdfOperationDialog,
    list_store: gio::ListStore,
    list_view: gtk4::ListView,
}

impl PageReorderDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Reorder Pages", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        // Create list store for pages
        let list_store = gio::ListStore::new(PageItemObject::static_type());
        for i in 0..total {
            list_store.append(&PageItemObject::new(i, total));
        }

        // Create list view with drag-and-drop
        let factory = gtk4::SignalListItemFactory::new();
        factory.connect_setup(clone!(@strong list_store => move |_factory, list_item| {
            let box_ = GtkBox::new(Orientation::Horizontal, 6);
            box_.set_margin_top(6);
            box_.set_margin_bottom(6);
            box_.set_margin_start(12);
            box_.set_margin_end(12);

            let label = Label::new(None);
            label.set_halign(gtk4::Align::Start);
            label.set_hexpand(true);
            box_.append(&label);

            let drag_handle = Button::from_icon_name("drag-indicator-symbolic");
            drag_handle.add_css_class("flat");
            box_.append(&drag_handle);

            list_item.set_child(Some(&box_));
        }));

        factory.connect_bind(clone!(@strong list_store => move |_factory, list_item| {
            if let Some(item) = list_item.item().and_then(|i| i.downcast_ref::<PageItemObject>()) {
                if let Some(box_) = list_item.child().and_then(|c| c.downcast_ref::<GtkBox>()) {
                    if let Some(label) = box_.first_child().and_then(|c| c.downcast_ref::<Label>()) {
                        label.set_text(&item.property::<String>("label"));
                    }
                }
            }
        }));

        let selection_model = gtk4::SingleSelection::new(Some(list_store.clone()));
        let list_view = gtk4::ListView::new(Some(selection_model), Some(factory));
        list_view.set_vexpand(true);

        // Enable drag-and-drop reordering
        let drag_source = DragSource::new();
        drag_source.set_actions(gdk::DragAction::MOVE);
        drag_source.connect_prepare(clone!(@strong list_view => move |_source, x, y| {
            if let Some(selection) = list_view.model().and_then(|m| m.downcast_ref::<gtk4::SingleSelection>()) {
                if let Some(item) = selection.item(list_view.cursor_position()) {
                    let provider = ContentProvider::for_value(&item.to_value());
                    return Some(provider);
                }
            }
            None
        }));
        list_view.add_controller(drag_source);

        let drop_target = DropTarget::new(PageItemObject::static_type(), gdk::DragAction::MOVE);
        drop_target.connect_drop(clone!(@strong list_store, @strong list_view => move |_target, value, x, y| {
            if let Ok(item) = value.get::<PageItemObject>() {
                let from_index = item.property::<u32>("index");
                let drop_position = list_view.cursor_position();

                // Remove from old position and insert at new position
                if from_index != drop_position {
                    list_store.remove(from_index);
                    list_store.insert(drop_position, &item);

                    // Update indices
                    for i in 0..list_store.n_items() {
                        if let Some(obj) = list_store.item(i).and_then(|o| o.downcast_ref::<PageItemObject>()) {
                            obj.set_property("index", i as u32);
                            obj.set_property("label", &format!("Page {}", i + 1));
                        }
                    }
                }
                true
            } else {
                false
            }
        }));
        list_view.add_controller(drop_target);

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&list_view));
        scrolled.set_vexpand(true);
        scrolled.set_size_request(-1, 300);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let hint = Label::new(Some("Drag and drop pages to reorder them"));
        hint.add_css_class("dim-label");
        content_box.append(&hint);
        content_box.append(&scrolled);

        base.dialog.set_child(Some(&content_box));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("apply", "Apply");
        base.dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("apply");

        Self {
            base,
            list_store,
            list_view,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<u32>) + 'static,
    {
        let list_store = self.list_store.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "apply" {
                let mut new_order = Vec::new();
                for i in 0..list_store.n_items() {
                    if let Some(item) = list_store.item(i).and_then(|o| o.downcast_ref::<PageItemObject>()) {
                        new_order.push(item.property::<u32>("index"));
                    }
                }
                callback(new_order);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Move Page Dialog
pub struct MovePageDialog {
    base: PdfOperationDialog,
    page_spin: SpinRow,
    position_spin: SpinRow,
}

impl MovePageDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Move Page", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let page_spin = SpinRow::new();
        page_spin.set_title("Page to Move");
        page_spin.set_subtitle(&format!("Select page to move (1-{})", total));
        page_spin.set_adjustment(&gtk4::Adjustment::new(1.0, 1.0, total as f64, 1.0, 5.0, 0.0));
        page_spin.set_numeric(true);

        let position_spin = SpinRow::new();
        position_spin.set_title("New Position");
        position_spin.set_subtitle(&format!("Insert at position (1-{})", total + 1));
        position_spin.set_adjustment(&gtk4::Adjustment::new(1.0, 1.0, (total + 1) as f64, 1.0, 5.0, 0.0));
        position_spin.set_numeric(true);

        let page_group = PreferencesGroup::new();
        page_group.set_title("Move Page");
        page_group.add(&page_spin);
        page_group.add(&position_spin);

        let page_page = PreferencesPage::new();
        page_page.add(&page_group);

        base.dialog.set_child(Some(&page_page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("move", "Move");
        base.dialog.set_response_appearance("move", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("move");

        Self {
            base,
            page_spin,
            position_spin,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(u32, u32) + 'static,
    {
        let page_spin = self.page_spin.clone();
        let position_spin = self.position_spin.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "move" {
                let from = page_spin.value() as u32 - 1; // Convert to 0-indexed
                let to = position_spin.value() as u32 - 1; // Convert to 0-indexed
                callback(from, to);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Delete Pages Dialog
pub struct DeletePagesDialog {
    base: PdfOperationDialog,
    list_store: gio::ListStore,
    list_view: gtk4::ListView,
}

impl DeletePagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Delete Pages", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let list_store = gio::ListStore::new(PageItemObject::static_type());
        for i in 0..total {
            list_store.append(&PageItemObject::new(i, total));
        }

        let factory = gtk4::SignalListItemFactory::new();
        factory.connect_setup(|_factory, list_item| {
            let check = gtk4::CheckButton::new();
            check.set_halign(gtk4::Align::Start);
            check.set_margin_top(6);
            check.set_margin_bottom(6);
            check.set_margin_start(12);
            check.set_margin_end(12);
            list_item.set_child(Some(&check));
        });

        factory.connect_bind(|_factory, list_item| {
            if let Some(item) = list_item.item().and_then(|i| i.downcast_ref::<PageItemObject>()) {
                if let Some(check) = list_item.child().and_then(|c| c.downcast_ref::<gtk4::CheckButton>()) {
                    check.set_label(&item.property::<String>("label"));
                }
            }
        });

        let selection_model = gtk4::MultiSelection::new(Some(list_store.clone()));
        let list_view = gtk4::ListView::new(Some(selection_model), Some(factory));
        list_view.set_vexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&list_view));
        scrolled.set_vexpand(true);
        scrolled.set_size_request(-1, 300);

        let content_box = GtkBox::new(Orientation::Vertical, 12);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let hint = Label::new(Some("Select pages to delete (Ctrl+Click for multiple)"));
        hint.add_css_class("dim-label");
        content_box.append(&hint);
        content_box.append(&scrolled);

        base.dialog.set_child(Some(&content_box));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("delete", "Delete");
        base.dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        base.dialog.set_default_response("delete");

        Self {
            base,
            list_store,
            list_view,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<u32>) + 'static,
    {
        let list_view = self.list_view.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "delete" {
                if let Some(selection) = list_view.model().and_then(|m| m.downcast_ref::<gtk4::MultiSelection>()) {
                    let mut indices = Vec::new();
                    let n_items = selection.model().n_items();
                    for i in 0..n_items {
                        if selection.is_selected(i) {
                            indices.push(i as u32);
                        }
                    }
                    if !indices.is_empty() {
                        callback(indices);
                    }
                }
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Rotate Pages Dialog
pub struct RotatePagesDialog {
    base: PdfOperationDialog,
    list_store: gio::ListStore,
    list_view: gtk4::ListView,
    rotation_combo: ComboRow,
}

impl RotatePagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Rotate Pages", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let list_store = gio::ListStore::new(PageItemObject::static_type());
        for i in 0..total {
            list_store.append(&PageItemObject::new(i, total));
        }

        let factory = gtk4::SignalListItemFactory::new();
        factory.connect_setup(|_factory, list_item| {
            let check = gtk4::CheckButton::new();
            check.set_halign(gtk4::Align::Start);
            check.set_margin_top(6);
            check.set_margin_bottom(6);
            check.set_margin_start(12);
            check.set_margin_end(12);
            list_item.set_child(Some(&check));
        });

        factory.connect_bind(|_factory, list_item| {
            if let Some(item) = list_item.item().and_then(|i| i.downcast_ref::<PageItemObject>()) {
                if let Some(check) = list_item.child().and_then(|c| c.downcast_ref::<gtk4::CheckButton>()) {
                    check.set_label(&item.property::<String>("label"));
                }
            }
        });

        let selection_model = gtk4::MultiSelection::new(Some(list_store.clone()));
        let list_view = gtk4::ListView::new(Some(selection_model), Some(factory));
        list_view.set_vexpand(true);

        let rotation_combo = ComboRow::new();
        rotation_combo.set_title("Rotation");
        rotation_combo.set_subtitle("Select rotation angle");
        for angle in &["90° clockwise", "180°", "270° clockwise (90° counter-clockwise)"] {
            rotation_combo.append_text(angle);
        }
        rotation_combo.set_selected(0);

        let pages_group = PreferencesGroup::new();
        pages_group.set_title("Select Pages");

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&list_view));
        scrolled.set_vexpand(true);
        scrolled.set_size_request(-1, 250);

        pages_group.add(&scrolled);

        let options_group = PreferencesGroup::new();
        options_group.set_title("Rotation");
        options_group.add(&rotation_combo);

        let pages_page = PreferencesPage::new();
        pages_page.add(&pages_group);
        pages_page.add(&options_group);

        base.dialog.set_child(Some(&pages_page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("rotate", "Rotate");
        base.dialog.set_response_appearance("rotate", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("rotate");

        Self {
            base,
            list_store,
            list_view,
            rotation_combo,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<u32>, i32) + 'static,
    {
        let list_view = self.list_view.clone();
        let rotation_combo = self.rotation_combo.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "rotate" {
                let rotation = match rotation_combo.selected() {
                    0 => 90,
                    1 => 180,
                    2 => 270,
                    _ => 90,
                };

                if let Some(selection) = list_view.model().and_then(|m| m.downcast_ref::<gtk4::MultiSelection>()) {
                    let mut indices = Vec::new();
                    let n_items = selection.model().n_items();
                    for i in 0..n_items {
                        if selection.is_selected(i) {
                            indices.push(i as u32);
                        }
                    }
                    if !indices.is_empty() {
                        callback(indices, rotation);
                    }
                }
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Insert Blank Page Dialog
pub struct InsertBlankPageDialog {
    base: PdfOperationDialog,
    position_spin: SpinRow,
}

impl InsertBlankPageDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Insert Blank Page", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let position_spin = SpinRow::new();
        position_spin.set_title("Position");
        position_spin.set_subtitle(&format!("Insert at position (1-{})", total + 1));
        position_spin.set_adjustment(&gtk4::Adjustment::new((total + 1) as f64, 1.0, (total + 1) as f64, 1.0, 5.0, 0.0));
        position_spin.set_numeric(true);

        let group = PreferencesGroup::new();
        group.set_title("Insert Blank Page");
        group.add(&position_spin);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("insert", "Insert");
        base.dialog.set_response_appearance("insert", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("insert");

        Self {
            base,
            position_spin,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(u32) + 'static,
    {
        let position_spin = self.position_spin.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "insert" {
                let at = position_spin.value() as u32 - 1; // Convert to 0-indexed
                callback(at);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Extract Pages Dialog
pub struct ExtractPagesDialog {
    base: PdfOperationDialog,
    list_store: gio::ListStore,
    list_view: gtk4::ListView,
    output_entry: EntryRow,
}

impl ExtractPagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Extract Pages", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let list_store = gio::ListStore::new(PageItemObject::static_type());
        for i in 0..total {
            list_store.append(&PageItemObject::new(i, total));
        }

        let factory = gtk4::SignalListItemFactory::new();
        factory.connect_setup(|_factory, list_item| {
            let check = gtk4::CheckButton::new();
            check.set_halign(gtk4::Align::Start);
            check.set_margin_top(6);
            check.set_margin_bottom(6);
            check.set_margin_start(12);
            check.set_margin_end(12);
            list_item.set_child(Some(&check));
        });

        factory.connect_bind(|_factory, list_item| {
            if let Some(item) = list_item.item().and_then(|i| i.downcast_ref::<PageItemObject>()) {
                if let Some(check) = list_item.child().and_then(|c| c.downcast_ref::<gtk4::CheckButton>()) {
                    check.set_label(&item.property::<String>("label"));
                }
            }
        });

        let selection_model = gtk4::MultiSelection::new(Some(list_store.clone()));
        let list_view = gtk4::ListView::new(Some(selection_model), Some(factory));
        list_view.set_vexpand(true);

        let output_entry = EntryRow::new();
        output_entry.set_title("Output File");
        output_entry.set_subtitle("Path for extracted PDF");
        output_entry.set_text(&format!("extracted_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let pages_group = PreferencesGroup::new();
        pages_group.set_title("Select Pages to Extract");

        let scrolled = ScrolledWindow::new();
        scrolled.set_child(Some(&list_view));
        scrolled.set_vexpand(true);
        scrolled.set_size_request(-1, 250);

        pages_group.add(&scrolled);

        let output_group = PreferencesGroup::new();
        output_group.set_title("Output");
        output_group.add(&output_entry);

        let page = PreferencesPage::new();
        page.add(&pages_group);
        page.add(&output_group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("extract", "Extract");
        base.dialog.set_response_appearance("extract", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("extract");

        Self {
            base,
            list_store,
            list_view,
            output_entry,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<u32>, PathBuf) + 'static,
    {
        let list_view = self.list_view.clone();
        let output_entry = self.output_entry.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "extract" {
                let output_path = PathBuf::from(output_entry.text().to_string());

                if let Some(selection) = list_view.model().and_then(|m| m.downcast_ref::<gtk4::MultiSelection>()) {
                    let mut indices = Vec::new();
                    let n_items = selection.model().n_items();
                    for i in 0..n_items {
                        if selection.is_selected(i) {
                            indices.push(i as u32);
                        }
                    }
                    if !indices.is_empty() {
                        callback(indices, output_path);
                    }
                }
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Split PDF Dialog
pub struct SplitPdfDialog {
    base: PdfOperationDialog,
    split_mode_combo: ComboRow,
    pages_per_file_spin: SpinRow,
    output_dir_entry: EntryRow,
}

impl SplitPdfDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Split PDF", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let split_mode_combo = ComboRow::new();
        split_mode_combo.set_title("Split Mode");
        split_mode_combo.set_subtitle("How to split the PDF");
        split_mode_combo.append_text("Every N pages");
        split_mode_combo.append_text("By page ranges (e.g., 1-5, 6-10)");
        split_mode_combo.set_selected(0);

        let pages_per_file_spin = SpinRow::new();
        pages_per_file_spin.set_title("Pages per File");
        pages_per_file_spin.set_subtitle(&format!("Number of pages in each split file (1-{})", total));
        pages_per_file_spin.set_adjustment(&gtk4::Adjustment::new(1.0, 1.0, total as f64, 1.0, 5.0, 0.0));
        pages_per_file_spin.set_numeric(true);

        let output_dir_entry = EntryRow::new();
        output_dir_entry.set_title("Output Directory");
        output_dir_entry.set_subtitle("Directory to save split files");
        output_dir_entry.set_text(&std::env::temp_dir().join("pdf_split").to_string_lossy());

        let group = PreferencesGroup::new();
        group.set_title("Split Options");
        group.add(&split_mode_combo);
        group.add(&pages_per_file_spin);
        group.add(&output_dir_entry);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("split", "Split");
        base.dialog.set_response_appearance("split", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("split");

        Self {
            base,
            split_mode_combo,
            pages_per_file_spin,
            output_dir_entry,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<(u32, u32)>, PathBuf) + 'static,
    {
        let split_mode_combo = self.split_mode_combo.clone();
        let pages_per_file_spin = self.pages_per_file_spin.clone();
        let output_dir_entry = self.output_dir_entry.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "split" {
                let output_dir = PathBuf::from(output_dir_entry.text().to_string());
                let mode = split_mode_combo.selected();
                let pages_per = pages_per_file_spin.value() as u32;

                let mut ranges = Vec::new();
                if mode == 0 {
                    // Every N pages
                    let total = 100; // Would get from model in real implementation
                    let mut start = 0;
                    while start < total {
                        let end = (start + pages_per - 1).min(total - 1);
                        ranges.push((start, end));
                        start += pages_per;
                    }
                }

                callback(ranges, output_dir);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Convert to Image Dialog
pub struct ConvertToImageDialog {
    base: PdfOperationDialog,
    format_combo: ComboRow,
    dpi_spin: SpinRow,
    quality_spin: SpinRow,
    page_range_combo: ComboRow,
    custom_pages_entry: EntryRow,
    output_dir_entry: EntryRow,
    include_annotations: SwitchRow,
}

impl ConvertToImageDialog {
    pub fn new(
        format: ConversionFormat,
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Convert to Images", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let format_combo = ComboRow::new();
        format_combo.set_title("Image Format");
        for fmt in &["PNG", "JPEG", "TIFF"] {
            format_combo.append_text(fmt);
        }
        format_combo.set_selected(match format {
            ConversionFormat::Png => 0,
            ConversionFormat::Jpeg => 1,
            ConversionFormat::Tiff => 2,
            _ => 0,
        });

        let dpi_spin = SpinRow::new();
        dpi_spin.set_title("DPI");
        dpi_spin.set_subtitle("Resolution for rendered images (72-600)");
        dpi_spin.set_adjustment(&gtk4::Adjustment::new(150.0, 72.0, 600.0, 1.0, 10.0, 0.0));
        dpi_spin.set_numeric(true);

        let quality_spin = SpinRow::new();
        quality_spin.set_title("Quality");
        quality_spin.set_subtitle("JPEG/WebP quality (1-100)");
        quality_spin.set_adjustment(&gtk4::Adjustment::new(90.0, 1.0, 100.0, 1.0, 5.0, 0.0));
        quality_spin.set_numeric(true);

        let page_range_combo = ComboRow::new();
        page_range_combo.set_title("Page Range");
        page_range_combo.append_text("All pages");
        page_range_combo.append_text("Current page only");
        page_range_combo.append_text("Page range (e.g., 1-5)");
        page_range_combo.append_text("Custom pages (e.g., 1,3,5)");
        page_range_combo.set_selected(0);

        let custom_pages_entry = EntryRow::new();
        custom_pages_entry.set_title("Custom Pages");
        custom_pages_entry.set_subtitle("Comma-separated page numbers (1-indexed)");
        custom_pages_entry.set_visible(false);

        let output_dir_entry = EntryRow::new();
        output_dir_entry.set_title("Output Directory");
        output_dir_entry.set_subtitle("Directory to save images");
        output_dir_entry.set_text(&std::env::temp_dir().join("pdf_images").to_string_lossy());

        let include_annotations = SwitchRow::new();
        include_annotations.set_title("Include Annotations");
        include_annotations.set_subtitle("Render annotations on output images");
        include_annotations.set_active(true);

        let group = PreferencesGroup::new();
        group.set_title("Conversion Options");
        group.add(&format_combo);
        group.add(&dpi_spin);
        group.add(&quality_spin);
        group.add(&page_range_combo);
        group.add(&custom_pages_entry);
        group.add(&output_dir_entry);
        group.add(&include_annotations);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("convert", "Convert");
        base.dialog.set_response_appearance("convert", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("convert");

        // Show/hide custom pages entry based on selection
        page_range_combo.connect_selected_item_notify(clone!(@strong custom_pages_entry => move |combo| {
            custom_pages_entry.set_visible(combo.selected() == 3);
        }));

        Self {
            base,
            format_combo,
            dpi_spin,
            quality_spin,
            page_range_combo,
            custom_pages_entry,
            output_dir_entry,
            include_annotations,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(ConversionFormat, ConversionOptions) + 'static,
    {
        let format_combo = self.format_combo.clone();
        let dpi_spin = self.dpi_spin.clone();
        let quality_spin = self.quality_spin.clone();
        let page_range_combo = self.page_range_combo.clone();
        let custom_pages_entry = self.custom_pages_entry.clone();
        let output_dir_entry = self.output_dir_entry.clone();
        let include_annotations = self.include_annotations.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "convert" {
                let format = match format_combo.selected() {
                    0 => ConversionFormat::Png,
                    1 => ConversionFormat::Jpeg,
                    2 => ConversionFormat::Tiff,
                    _ => ConversionFormat::Png,
                };

                let page_range = match page_range_combo.selected() {
                    0 => PageRange::All,
                    1 => PageRange::Pages(vec![]), // Would get current page
                    2 => {
                        // Parse range from custom entry
                        let text = custom_pages_entry.text();
                        if text.contains('-') {
                            let parts: Vec<&str> = text.split('-').collect();
                            if parts.len() == 2 {
                                if let (Ok(start), Ok(end)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                                    PageRange::Range(start, end)
                                } else {
                                    PageRange::All
                                }
                            } else {
                                PageRange::All
                            }
                        } else {
                            PageRange::All
                        }
                    }
                    3 => {
                        // Parse custom pages
                        let text = custom_pages_entry.text();
                        let pages: Vec<u32> = text.split(',')
                            .filter_map(|s| s.trim().parse().ok())
                            .collect();
                        if pages.is_empty() {
                            PageRange::All
                        } else {
                            PageRange::Pages(pages)
                        }
                    }
                    _ => PageRange::All,
                };

                let options = ConversionOptions {
                    page_range: Some(page_range),
                    dpi: Some(dpi_spin.value() as u32),
                    quality: Some(quality_spin.value() as u8),
                    include_annotations: include_annotations.is_active(),
                    include_form_fields: false,
                    output_dir: Some(PathBuf::from(output_dir_entry.text().to_string())),
                    ..Default::default()
                };

                callback(format, options);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Convert to Text Dialog
pub struct ConvertToTextDialog {
    base: PdfOperationDialog,
    page_range_combo: ComboRow,
    custom_pages_entry: EntryRow,
    output_file_entry: EntryRow,
    include_annotations: SwitchRow,
}

impl ConvertToTextDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Convert to Text", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let page_range_combo = ComboRow::new();
        page_range_combo.set_title("Page Range");
        page_range_combo.append_text("All pages");
        page_range_combo.append_text("Current page only");
        page_range_combo.append_text("Page range (e.g., 1-5)");
        page_range_combo.append_text("Custom pages (e.g., 1,3,5)");
        page_range_combo.set_selected(0);

        let custom_pages_entry = EntryRow::new();
        custom_pages_entry.set_title("Custom Pages");
        custom_pages_entry.set_subtitle("Comma-separated page numbers (1-indexed)");
        custom_pages_entry.set_visible(false);

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output File");
        output_file_entry.set_subtitle("Path for text file");
        output_file_entry.set_text(&format!("extracted_{}.txt", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let include_annotations = SwitchRow::new();
        include_annotations.set_title("Include Annotations");
        include_annotations.set_subtitle("Include annotation content in output");
        include_annotations.set_active(false);

        let group = PreferencesGroup::new();
        group.set_title("Conversion Options");
        group.add(&page_range_combo);
        group.add(&custom_pages_entry);
        group.add(&output_file_entry);
        group.add(&include_annotations);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("convert", "Convert");
        base.dialog.set_response_appearance("convert", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("convert");

        page_range_combo.connect_selected_item_notify(clone!(@strong custom_pages_entry => move |combo| {
            custom_pages_entry.set_visible(combo.selected() == 3);
        }));

        Self {
            base,
            page_range_combo,
            custom_pages_entry,
            output_file_entry,
            include_annotations,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(ConversionOptions, PathBuf) + 'static,
    {
        let page_range_combo = self.page_range_combo.clone();
        let custom_pages_entry = self.custom_pages_entry.clone();
        let output_file_entry = self.output_file_entry.clone();
        let include_annotations = self.include_annotations.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "convert" {
                let page_range = match page_range_combo.selected() {
                    0 => PageRange::All,
                    1 => PageRange::Pages(vec![]),
                    2 => PageRange::Range(1, 1), // Would parse from entry
                    3 => {
                        let text = custom_pages_entry.text();
                        let pages: Vec<u32> = text.split(',')
                            .filter_map(|s| s.trim().parse().ok())
                            .collect();
                        if pages.is_empty() { PageRange::All } else { PageRange::Pages(pages) }
                    }
                    _ => PageRange::All,
                };

                let options = ConversionOptions {
                    page_range: Some(page_range),
                    include_annotations: include_annotations.is_active(),
                    include_form_fields: false,
                    output_dir: None,
                    ..Default::default()
                };

                let output_path = PathBuf::from(output_file_entry.text().to_string());
                callback(options, output_path);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Convert to JSON Dialog
pub struct ConvertToJsonDialog {
    base: PdfOperationDialog,
    page_range_combo: ComboRow,
    custom_pages_entry: EntryRow,
    output_file_entry: EntryRow,
    include_annotations: SwitchRow,
    include_form_fields: SwitchRow,
}

impl ConvertToJsonDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("Convert to JSON", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let page_range_combo = ComboRow::new();
        page_range_combo.set_title("Page Range");
        page_range_combo.append_text("All pages");
        page_range_combo.append_text("Current page only");
        page_range_combo.append_text("Page range (e.g., 1-5)");
        page_range_combo.append_text("Custom pages (e.g., 1,3,5)");
        page_range_combo.set_selected(0);

        let custom_pages_entry = EntryRow::new();
        custom_pages_entry.set_title("Custom Pages");
        custom_pages_entry.set_subtitle("Comma-separated page numbers (1-indexed)");
        custom_pages_entry.set_visible(false);

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output File");
        output_file_entry.set_subtitle("Path for JSON file");
        output_file_entry.set_text(&format!("pdf_data_{}.json", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let include_annotations = SwitchRow::new();
        include_annotations.set_title("Include Annotations");
        include_annotations.set_active(true);

        let include_form_fields = SwitchRow::new();
        include_form_fields.set_title("Include Form Fields");
        include_form_fields.set_active(true);

        let group = PreferencesGroup::new();
        group.set_title("Conversion Options");
        group.add(&page_range_combo);
        group.add(&custom_pages_entry);
        group.add(&output_file_entry);
        group.add(&include_annotations);
        group.add(&include_form_fields);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("convert", "Convert");
        base.dialog.set_response_appearance("convert", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("convert");

        page_range_combo.connect_selected_item_notify(clone!(@strong custom_pages_entry => move |combo| {
            custom_pages_entry.set_visible(combo.selected() == 3);
        }));

        Self {
            base,
            page_range_combo,
            custom_pages_entry,
            output_file_entry,
            include_annotations,
            include_form_fields,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(ConversionOptions, PathBuf) + 'static,
    {
        let page_range_combo = self.page_range_combo.clone();
        let custom_pages_entry = self.custom_pages_entry.clone();
        let output_file_entry = self.output_file_entry.clone();
        let include_annotations = self.include_annotations.clone();
        let include_form_fields = self.include_form_fields.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "convert" {
                let page_range = match page_range_combo.selected() {
                    0 => PageRange::All,
                    1 => PageRange::Pages(vec![]),
                    2 => PageRange::Range(1, 1),
                    3 => {
                        let text = custom_pages_entry.text();
                        let pages: Vec<u32> = text.split(',')
                            .filter_map(|s| s.trim().parse().ok())
                            .collect();
                        if pages.is_empty() { PageRange::All } else { PageRange::Pages(pages) }
                    }
                    _ => PageRange::All,
                };

                let options = ConversionOptions {
                    page_range: Some(page_range),
                    include_annotations: include_annotations.is_active(),
                    include_form_fields: include_form_fields.is_active(),
                    output_dir: None,
                    ..Default::default()
                };

                let output_path = PathBuf::from(output_file_entry.text().to_string());
                callback(options, output_path);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// OCR Dialog
#[cfg(feature = "ocr")]
pub struct OcrDialog {
    base: PdfOperationDialog,
    language_combo: ComboRow,
    page_range_combo: ComboRow,
    custom_pages_entry: EntryRow,
    output_file_entry: EntryRow,
}

#[cfg(feature = "ocr")]
impl OcrDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let total = pdf_model.total_pages();
        let base = PdfOperationDialog::new("OCR (Make Searchable)", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let language_combo = ComboRow::new();
        language_combo.set_title("OCR Language");
        for lang in &["eng (English)", "spa (Spanish)", "fra (French)", "deu (German)", "ita (Italian)", "por (Portuguese)", "chi_sim (Chinese Simplified)", "chi_tra (Chinese Traditional)", "jpn (Japanese)", "kor (Korean)"] {
            language_combo.append_text(lang);
        }
        language_combo.set_selected(0);

        let page_range_combo = ComboRow::new();
        page_range_combo.set_title("Page Range");
        page_range_combo.append_text("All pages");
        page_range_combo.append_text("Current page only");
        page_range_combo.append_text("Page range (e.g., 1-5)");
        page_range_combo.append_text("Custom pages (e.g., 1,3,5)");
        page_range_combo.set_selected(0);

        let custom_pages_entry = EntryRow::new();
        custom_pages_entry.set_title("Custom Pages");
        custom_pages_entry.set_subtitle("Comma-separated page numbers (1-indexed)");
        custom_pages_entry.set_visible(false);

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output File");
        output_file_entry.set_subtitle("Path for searchable PDF");
        output_file_entry.set_text(&format!("ocr_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let group = PreferencesGroup::new();
        group.set_title("OCR Options");
        group.add(&language_combo);
        group.add(&page_range_combo);
        group.add(&custom_pages_entry);
        group.add(&output_file_entry);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("ocr", "Run OCR");
        base.dialog.set_response_appearance("ocr", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("ocr");

        page_range_combo.connect_selected_item_notify(clone!(@strong custom_pages_entry => move |combo| {
            custom_pages_entry.set_visible(combo.selected() == 3);
        }));

        Self {
            base,
            language_combo,
            page_range_combo,
            custom_pages_entry,
            output_file_entry,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(String, ConversionOptions, PathBuf) + 'static,
    {
        let language_combo = self.language_combo.clone();
        let page_range_combo = self.page_range_combo.clone();
        let custom_pages_entry = self.custom_pages_entry.clone();
        let output_file_entry = self.output_file_entry.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "ocr" {
                let language = match language_combo.selected() {
                    0 => "eng",
                    1 => "spa",
                    2 => "fra",
                    3 => "deu",
                    4 => "ita",
                    5 => "por",
                    6 => "chi_sim",
                    7 => "chi_tra",
                    8 => "jpn",
                    9 => "kor",
                    _ => "eng",
                }.to_string();

                let page_range = match page_range_combo.selected() {
                    0 => PageRange::All,
                    1 => PageRange::Pages(vec![]),
                    2 => PageRange::Range(1, 1),
                    3 => {
                        let text = custom_pages_entry.text();
                        let pages: Vec<u32> = text.split(',')
                            .filter_map(|s| s.trim().parse().ok())
                            .collect();
                        if pages.is_empty() { PageRange::All } else { PageRange::Pages(pages) }
                    }
                    _ => PageRange::All,
                };

                let options = ConversionOptions {
                    page_range: Some(page_range),
                    ocr_language: Some(language.clone()),
                    output_dir: None,
                    ..Default::default()
                };

                let output_path = PathBuf::from(output_file_entry.text().to_string());
                callback(language, options, output_path);
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Convert from DOCX Dialog (feature-gated)
#[cfg(feature = "docx")]
pub struct ConvertFromDocxDialog {
    base: PdfOperationDialog,
    source_file_entry: EntryRow,
    output_file_entry: EntryRow,
}

#[cfg(feature = "docx")]
impl ConvertFromDocxDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let base = PdfOperationDialog::new("Convert DOCX to PDF", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let source_file_entry = EntryRow::new();
        source_file_entry.set_title("Source DOCX File");
        source_file_entry.set_subtitle("Select DOCX file to convert");

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output PDF File");
        output_file_entry.set_subtitle("Path for converted PDF");
        output_file_entry.set_text(&format!("converted_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let group = PreferencesGroup::new();
        group.set_title("Conversion Options");
        group.add(&source_file_entry);
        group.add(&output_file_entry);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("convert", "Convert");
        base.dialog.set_response_appearance("convert", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("convert");

        Self {
            base,
            source_file_entry,
            output_file_entry,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(PathBuf, PathBuf) + 'static,
    {
        let source_file_entry = self.source_file_entry.clone();
        let output_file_entry = self.output_file_entry.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "convert" {
                let source = PathBuf::from(source_file_entry.text().to_string());
                let output = PathBuf::from(output_file_entry.text().to_string());
                if !source.as_os_str().is_empty() && !output.as_os_str().is_empty() {
                    callback(source, output);
                }
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Convert from Images Dialog
pub struct ConvertFromImagesDialog {
    base: PdfOperationDialog,
    source_files_entry: EntryRow,
    output_file_entry: EntryRow,
}

impl ConvertFromImagesDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let base = PdfOperationDialog::new("Convert Images to PDF", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let source_files_entry = EntryRow::new();
        source_files_entry.set_title("Image Files");
        source_files_entry.set_subtitle("Select images to convert (comma-separated)");

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output PDF File");
        output_file_entry.set_subtitle("Path for converted PDF");
        output_file_entry.set_text(&format!("images_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let group = PreferencesGroup::new();
        group.set_title("Conversion Options");
        group.add(&source_files_entry);
        group.add(&output_file_entry);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("convert", "Convert");
        base.dialog.set_response_appearance("convert", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("convert");

        Self {
            base,
            source_files_entry,
            output_file_entry,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<PathBuf>, PathBuf) + 'static,
    {
        let source_files_entry = self.source_files_entry.clone();
        let output_file_entry = self.output_file_entry.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "convert" {
                let sources_text = source_files_entry.text().to_string();
                let sources: Vec<PathBuf> = sources_text.split(',')
                    .map(|s| PathBuf::from(s.trim()))
                    .filter(|p| p.exists())
                    .collect();
                let output = PathBuf::from(output_file_entry.text().to_string());

                if !sources.is_empty() && !output.as_os_str().is_empty() {
                    callback(sources, output);
                }
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Compress PDF Dialog
pub struct CompressPdfDialog {
    base: PdfOperationDialog,
    quality_combo: ComboRow,
    output_file_entry: EntryRow,
    remove_unused: SwitchRow,
    downsample_images: SwitchRow,
    image_dpi_spin: SpinRow,
}

impl CompressPdfDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let base = PdfOperationDialog::new("Compress PDF", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let quality_combo = ComboRow::new();
        quality_combo.set_title("Compression Quality");
        quality_combo.set_subtitle("Higher quality = larger file size");
        for level in &["Low (smallest)", "Medium", "High (best quality)"] {
            quality_combo.append_text(level);
        }
        quality_combo.set_selected(1);

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output File");
        output_file_entry.set_subtitle("Path for compressed PDF");
        output_file_entry.set_text(&format!("compressed_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let remove_unused = SwitchRow::new();
        remove_unused.set_title("Remove Unused Objects");
        remove_unused.set_subtitle("Remove duplicate fonts, unused resources, etc.");
        remove_unused.set_active(true);

        let downsample_images = SwitchRow::new();
        downsample_images.set_title("Downsample Images");
        downsample_images.set_subtitle("Reduce image resolution to target DPI");
        downsample_images.set_active(true);

        let image_dpi_spin = SpinRow::new();
        image_dpi_spin.set_title("Target Image DPI");
        image_dpi_spin.set_subtitle("Resolution for downsampled images (72-300)");
        image_dpi_spin.set_adjustment(&gtk4::Adjustment::new(150.0, 72.0, 300.0, 1.0, 10.0, 0.0));
        image_dpi_spin.set_numeric(true);

        let group = PreferencesGroup::new();
        group.set_title("Compression Options");
        group.add(&quality_combo);
        group.add(&output_file_entry);
        group.add(&remove_unused);
        group.add(&downsample_images);
        group.add(&image_dpi_spin);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("compress", "Compress");
        base.dialog.set_response_appearance("compress", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("compress");

        Self {
            base,
            quality_combo,
            output_file_entry,
            remove_unused,
            downsample_images,
            image_dpi_spin,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(u8, PathBuf, bool, bool, u32) + 'static,
    {
        let quality_combo = self.quality_combo.clone();
        let output_file_entry = self.output_file_entry.clone();
        let remove_unused = self.remove_unused.clone();
        let downsample_images = self.downsample_images.clone();
        let image_dpi_spin = self.image_dpi_spin.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "compress" {
                let quality = match quality_combo.selected() {
                    0 => 50,  // Low
                    1 => 75,  // Medium
                    2 => 90,  // High
                    _ => 75,
                };
                let output_path = PathBuf::from(output_file_entry.text().to_string());
                callback(
                    quality,
                    output_path,
                    remove_unused.is_active(),
                    downsample_images.is_active(),
                    image_dpi_spin.value() as u32,
                );
            }
            dialog.close();
        });

        self.base.present();
    }
}

/// Merge PDFs Dialog
pub struct MergePdfsDialog {
    base: PdfOperationDialog,
    files_entry: EntryRow,
    output_file_entry: EntryRow,
}

impl MergePdfsDialog {
    pub fn new(
        pdf_model: Arc<PdfModel>,
        pdf_controller: Arc<PdfController>,
        app_view: Arc<AppView>,
    ) -> Self {
        let base = PdfOperationDialog::new("Merge PDFs", pdf_model.clone(), pdf_controller.clone(), app_view.clone());

        let files_entry = EntryRow::new();
        files_entry.set_title("PDF Files to Merge");
        files_entry.set_subtitle("Comma-separated paths (current PDF is included first)");

        let output_file_entry = EntryRow::new();
        output_file_entry.set_title("Output File");
        output_file_entry.set_subtitle("Path for merged PDF");
        output_file_entry.set_text(&format!("merged_{}.pdf", chrono::Local::now().format("%Y%m%d_%H%M%S")));

        let group = PreferencesGroup::new();
        group.set_title("Merge Options");
        group.add(&files_entry);
        group.add(&output_file_entry);

        let page = PreferencesPage::new();
        page.add(&group);

        base.dialog.set_child(Some(&page));
        base.dialog.add_response("cancel", "Cancel");
        base.dialog.add_response("merge", "Merge");
        base.dialog.set_response_appearance("merge", adw::ResponseAppearance::Suggested);
        base.dialog.set_default_response("merge");

        Self {
            base,
            files_entry,
            output_file_entry,
        }
    }

    pub fn run<F>(&self, callback: F)
    where
        F: FnOnce(Vec<PathBuf>, PathBuf) + 'static,
    {
        let files_entry = self.files_entry.clone();
        let output_file_entry = self.output_file_entry.clone();
        let dialog = self.base.dialog.clone();

        dialog.connect_response(move |dialog, response| {
            if response == "merge" {
                let files_text = files_entry.text().to_string();
                let mut files: Vec<PathBuf> = files_text.split(',')
                    .map(|s| PathBuf::from(s.trim()))
                    .filter(|p| !p.as_os_str().is_empty() && p.exists())
                    .collect();
                let output = PathBuf::from(output_file_entry.text().to_string());

                if !files.is_empty() && !output.as_os_str().is_empty() {
                    callback(files, output);
                }
            }
            dialog.close();
        });

        self.base.present();
    }
}

// Re-export all dialogs
pub use self::PageReorderDialog;
pub use self::MovePageDialog;
pub use self::DeletePagesDialog;
pub use self::RotatePagesDialog;
pub use self::InsertBlankPageDialog;
pub use self::ExtractPagesDialog;
pub use self::SplitPdfDialog;
pub use self::ConvertToImageDialog;
pub use self::ConvertToTextDialog;
pub use self::ConvertToJsonDialog;
pub use self::CompressPdfDialog;
pub use self::MergePdfsDialog;
#[cfg(feature = "ocr")]
pub use self::OcrDialog;
#[cfg(feature = "docx")]
pub use self::ConvertFromDocxDialog;
pub use self::ConvertFromImagesDialog;