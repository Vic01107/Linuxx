use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation, ScrolledWindow, Label, FlowBox, FlowBoxChild};

/// Sidebar component for thumbnails, layers, properties
pub struct Sidebar {
    container: GtkBox,
    title: String,
    content: FlowBox,
}

impl Sidebar {
    pub fn new(title: &str) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 6);
        container.add_css_class("sidebar");

        let title_label = Label::new(Some(title));
        title_label.add_css_class("sidebar-title");
        title_label.set_halign(gtk4::Align::Start);
        container.append(&title_label);

        let content = FlowBox::new();
        content.set_valign(gtk4::Align::Start);
        content.set_max_children_per_line(1);
        content.set_selection_mode(gtk4::SelectionMode::Single);

        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scrolled.set_child(Some(&content));
        container.append(&scrolled);

        Self {
            container,
            title: title.to_string(),
            content,
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    pub fn content(&self) -> &FlowBox {
        &self.content
    }

    pub fn clear(&self) {
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
        }
    }

    pub fn add_item(&self, child: FlowBoxChild) {
        self.content.append(&child);
    }
}