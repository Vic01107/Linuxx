use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Toolbar, ToolButton, Separator, ToolItem, Entry, Box as GtkBox, Orientation};

/// Shared toolbar components
pub struct ToolbarBuilder {
    toolbar: Toolbar,
}

impl ToolbarBuilder {
    pub fn new() -> Self {
        let toolbar = Toolbar::new();
        toolbar.add_css_class("shared-toolbar");
        Self { toolbar }
    }

    pub fn add_button(&mut self, icon: &str, tooltip: &str, action: &str) -> ToolButton {
        let btn = ToolButton::new(Some(icon));
        btn.set_tooltip_text(Some(tooltip));
        btn.set_action_name(Some(action));
        self.toolbar.append(&btn);
        btn
    }

    pub fn add_separator(&mut self) {
        self.toolbar.append(&Separator::new());
    }

    pub fn add_entry(&mut self, placeholder: &str, width: i32, action: &str) -> Entry {
        let entry = Entry::new();
        entry.set_placeholder_text(Some(placeholder));
        entry.set_width_chars(width);
        entry.set_activates_default(true);
        let item = ToolItem::new();
        item.set_child(Some(&entry));
        self.toolbar.append(&item);
        entry
    }

    pub fn add_spacer(&mut self) {
        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        let item = ToolItem::new();
        item.set_child(Some(&spacer));
        self.toolbar.append(&item);
    }

    pub fn build(self) -> Toolbar {
        self.toolbar
    }
}

impl Default for ToolbarBuilder {
    fn default() -> Self {
        Self::new()
    }
}