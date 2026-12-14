use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation, Label, Separator, ProgressBar};

/// Status bar component
pub struct StatusBar {
    container: GtkBox,
    left_section: GtkBox,
    center_section: GtkBox,
    right_section: GtkBox,
    status_label: Label,
    zoom_label: Label,
    page_label: Label,
    progress_bar: ProgressBar,
}

impl StatusBar {
    pub fn new() -> Self {
        let container = GtkBox::new(Orientation::Horizontal, 0);
        container.add_css_class("statusbar");
        container.set_height_request(24);

        let left_section = GtkBox::new(Orientation::Horizontal, 8);
        left_section.add_css_class("statusbar-section");

        let status_label = Label::new(Some("Ready"));
        status_label.add_css_class("status-label");
        left_section.append(&status_label);

        let center_section = GtkBox::new(Orientation::Horizontal, 8);
        center_section.add_css_class("statusbar-section");
        center_section.set_halign(gtk4::Align::Center);

        let right_section = GtkBox::new(Orientation::Horizontal, 8);
        right_section.add_css_class("statusbar-section");
        right_section.set_halign(gtk4::Align::End);
        right_section.set_hexpand(true);

        let page_label = Label::new(Some("Page 1/1"));
        page_label.add_css_class("status-label");
        right_section.append(&page_label);

        let sep1 = Separator::new(gtk4::Orientation::Vertical);
        right_section.append(&sep1);

        let zoom_label = Label::new(Some("100%"));
        zoom_label.add_css_class("status-label");
        right_section.append(&zoom_label);

        let progress_bar = ProgressBar::new();
        progress_bar.set_size_request(100, 16);
        progress_bar.set_visible(false);
        right_section.append(&progress_bar);

        container.append(&left_section);
        container.append(&center_section);
        container.append(&right_section);

        Self {
            container,
            left_section,
            center_section,
            right_section,
            status_label,
            zoom_label,
            page_label,
            progress_bar,
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    pub fn set_status(&self, text: &str) {
        self.status_label.set_text(text);
    }

    pub fn set_zoom(&self, zoom: f64) {
        self.zoom_label.set_text(&format!("{}%", (zoom * 100.0).round() as i32));
    }

    pub fn set_page(&self, current: u32, total: u32) {
        self.page_label.set_text(&format!("Page {}/{}", current, total));
    }

    pub fn set_progress(&self, fraction: f64, visible: bool) {
        self.progress_bar.set_fraction(fraction);
        self.progress_bar.set_visible(visible);
    }
}

impl Default for StatusBar {
    fn default() -> Self {
        Self::new()
    }
}