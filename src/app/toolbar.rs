use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Button, Image, Toolbar as GtkToolbar, Overflow};
use std::collections::HashMap;
use std::sync::Arc;
use crate::core::DocumentType;

/// Acción de toolbar con metadatos
#[derive(Clone)]
pub struct ToolbarAction {
    pub id: String,
    pub label: String,
    pub tooltip: String,
    pub icon_name: Option<String>,
    pub shortcut: Option<String>,
    pub callback: Arc<dyn Fn() + Send + Sync>,
    pub visible_when: ToolbarContext,
    pub action_type: ToolbarActionType,
    pub section: Option<ToolbarSection>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolbarActionType {
    Button,
    Toggle,
    Separator,
    MenuButton,
    SpinButton,
    ComboBox,
    Entry,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ToolbarSection {
    #[default]
    File,
    Edit,
    Format,
    Paragraph,
    Insert,
    Data,
    View,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ToolbarContext {
    #[default]
    Always,
    Writer,
    Calc,
    Impress,
    Pdf,
    TextSelection,
    ObjectSelected,
    CellEditing,
    PresentationMode,
}

/// Proveedor de acciones de toolbar por módulo
pub trait ToolbarProvider: Send + Sync {
    fn context(&self) -> ToolbarContext;
    fn actions(&self) -> Vec<ToolbarAction>;
    fn priority(&self) -> i32 { 0 } // mayor = más a la izquierda
}

/// Registry global de proveedores
pub struct ToolbarRegistry {
    providers: HashMap<ToolbarContext, Vec<Arc<dyn ToolbarProvider>>>,
    // Also index by DocumentType for easier lookup
    doc_providers: HashMap<DocumentType, Vec<Arc<dyn ToolbarProvider>>>,
}

impl ToolbarRegistry {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
            doc_providers: HashMap::new(),
        }
    }

    pub fn register(&mut self, provider: Arc<dyn ToolbarProvider>) {
        let ctx = provider.context();
        self.providers.entry(ctx).or_default().push(provider);
    }

    /// Register a provider for a specific document type
    pub fn register_provider(&mut self, doc_type: DocumentType, provider: Box<dyn ToolbarProvider>) {
        self.doc_providers.entry(doc_type).or_default().push(Arc::from(provider));
    }

    pub fn get_actions(&self, context: ToolbarContext) -> Vec<ToolbarAction> {
        let mut actions = Vec::new();

        // Always visible
        if let Some(providers) = self.providers.get(&ToolbarContext::Always) {
            for p in providers {
                actions.extend(p.actions());
            }
        }

        // Context-specific
        if context != ToolbarContext::Always {
            if let Some(providers) = self.providers.get(&context) {
                for p in providers {
                    actions.extend(p.actions());
                }
            }
        }

        // Sort by priority (high first), then by id for stability
        actions.sort_by(|a, b| {
            // Find provider priority (simplified: use action id as proxy)
            b.id.cmp(&a.id)
        });

        actions
    }

    /// Get actions for a document type
    pub fn get_actions_for_doc(&self, doc_type: DocumentType) -> Option<Vec<ToolbarAction>> {
        self.doc_providers.get(&doc_type).map(|providers| {
            let mut actions = Vec::new();
            for p in providers {
                actions.extend(p.actions());
            }
            actions
        })
    }
}

/// Widget toolbar personalizado
pub struct ToolbarWidget {
    toolbar: GtkToolbar,
    overflow: Overflow,
    action_buttons: HashMap<String, Button>,
}

impl ToolbarWidget {
    pub fn new() -> Self {
        let toolbar = GtkToolbar::new();
        toolbar.set_orientation(gtk4::Orientation::Horizontal);
        toolbar.add_css_class("office-toolbar");

        let overflow = Overflow::new();
        overflow.set_child(Some(&toolbar));

        Self {
            toolbar,
            overflow,
            action_buttons: HashMap::new(),
        }
    }

    pub fn widget(&self) -> &Overflow {
        &self.overflow
    }

    pub fn update_actions(&mut self, actions: Vec<ToolbarAction>) {
        // Clear existing
        while let Some(child) = self.toolbar.first_child() {
            self.toolbar.remove(&child);
        }
        self.action_buttons.clear();

        let mut last_section: Option<ToolbarSection> = None;

        for action in actions {
            // Add separator between sections
            if let Some(section) = action.section {
                if last_section != Some(section) {
                    if last_section.is_some() {
                        let sep = gtk4::Separator::new(gtk4::Orientation::Vertical);
                        sep.add_css_class("toolbar-separator");
                        self.toolbar.append(&sep);
                    }
                    last_section = Some(section);
                }
            }

            let button = match action.action_type {
                ToolbarActionType::Button | ToolbarActionType::Toggle => {
                    self.create_button(&action)
                }
                ToolbarActionType::Separator => {
                    let sep = gtk4::Separator::new(gtk4::Orientation::Vertical);
                    sep.add_css_class("toolbar-separator");
                    self.toolbar.append(&sep);
                    continue;
                }
                ToolbarActionType::MenuButton => {
                    self.create_menu_button(&action)
                }
                ToolbarActionType::SpinButton => {
                    self.create_spin_button(&action)
                }
                ToolbarActionType::ComboBox => {
                    self.create_combo_box(&action)
                }
                ToolbarActionType::Entry => {
                    self.create_entry(&action)
                }
            };

            if let Some(btn) = button {
                self.toolbar.append(&btn);
                self.action_buttons.insert(action.id.clone(), btn);
            }
        }
    }

    fn create_button(&self, action: &ToolbarAction) -> Option<Button> {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("toolbar-button");

        if let Some(icon) = &action.icon_name {
            let image = Image::from_icon_name(icon);
            image.set_icon_size(gtk4::IconSize::Normal);
            button.set_child(Some(&image));
            button.set_tooltip_text(Some(&format!("{} ({})", action.tooltip,
                action.shortcut.as_deref().unwrap_or(""))));
        } else {
            button.set_label(&action.label);
        }

        let callback = action.callback.clone();
        button.connect_clicked(move |_| callback());
        Some(button)
    }

    fn create_menu_button(&self, action: &ToolbarAction) -> Option<Button> {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("toolbar-button");

        if let Some(icon) = &action.icon_name {
            let image = Image::from_icon_name(icon);
            image.set_icon_size(gtk4::IconSize::Normal);
            button.set_child(Some(&image));
        } else {
            button.set_label(&action.label);
        }
        button.set_has_frame(true);

        // Popover menu would go here
        let callback = action.callback.clone();
        button.connect_clicked(move |_| callback());
        Some(button)
    }

    fn create_spin_button(&self, action: &ToolbarAction) -> Option<Button> {
        // Simplified: use button with entry-like behavior
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("toolbar-spin");
        button.set_label(&action.label);
        let callback = action.callback.clone();
        button.connect_clicked(move |_| callback());
        Some(button)
    }

    fn create_combo_box(&self, action: &ToolbarAction) -> Option<Button> {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("toolbar-combo");
        button.set_label(&action.label);
        let callback = action.callback.clone();
        button.connect_clicked(move |_| callback());
        Some(button)
    }

    fn create_entry(&self, action: &ToolbarAction) -> Option<Button> {
        // Use a button that activates an entry in popover
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("toolbar-entry-btn");
        if let Some(icon) = &action.icon_name {
            let image = Image::from_icon_name(icon);
            button.set_child(Some(&image));
        } else {
            button.set_label(&action.label);
        }
        let callback = action.callback.clone();
        button.connect_clicked(move |_| callback());
        Some(button)
    }
}

impl Default for ToolbarWidget {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder fluido para acciones
pub struct ToolbarActionBuilder {
    action: ToolbarAction,
}

impl ToolbarActionBuilder {
    pub fn new(id: &str, label: &str) -> Self {
        Self {
            action: ToolbarAction {
                id: id.to_string(),
                label: label.to_string(),
                tooltip: label.to_string(),
                icon_name: None,
                shortcut: None,
                callback: Arc::new(|| {}),
                visible_when: ToolbarContext::Always,
                action_type: ToolbarActionType::Button,
                section: None,
            }
        }
    }

    pub fn tooltip(mut self, tooltip: &str) -> Self {
        self.action.tooltip = tooltip.to_string();
        self
    }

    pub fn icon(mut self, icon_name: &str) -> Self {
        self.action.icon_name = Some(icon_name.to_string());
        self
    }

    pub fn shortcut(mut self, shortcut: &str) -> Self {
        self.action.shortcut = Some(shortcut.to_string());
        self
    }

    pub fn callback<F>(mut self, f: F) -> Self
    where F: Fn() + Send + Sync + 'static {
        self.action.callback = Arc::new(f);
        self
    }

    pub fn context(mut self, ctx: ToolbarContext) -> Self {
        self.action.visible_when = ctx;
        self
    }

    pub fn toggle(mut self) -> Self {
        self.action.action_type = ToolbarActionType::Toggle;
        self
    }

    pub fn menu(mut self) -> Self {
        self.action.action_type = ToolbarActionType::MenuButton;
        self
    }

    pub fn section(mut self, section: ToolbarSection) -> Self {
        self.action.section = Some(section);
        self
    }

    pub fn separator() -> ToolbarAction {
        ToolbarAction {
            id: "separator".to_string(),
            label: String::new(),
            tooltip: String::new(),
            icon_name: None,
            shortcut: None,
            callback: Arc::new(|| {}),
            visible_when: ToolbarContext::Always,
            action_type: ToolbarActionType::Separator,
            section: None,
        }
    }

    pub fn build(self) -> ToolbarAction {
        self.action
    }
}