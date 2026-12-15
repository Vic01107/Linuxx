use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, ScrolledWindow, Orientation, PolicyType, Widget};
use std::sync::Arc;

/// Trait para paneles de sidebar
pub trait SidebarPanel: Send + Sync {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn icon(&self) -> Option<&str>;
    fn widget(&self) -> &Widget;
    fn context(&self) -> SidebarContext;
    fn on_context_change(&self, _context: SidebarContext) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SidebarContext {
    #[default]
    Writer,
    Calc,
    Impress,
    Pdf,
}

/// Stack de sidebars con navegación por tabs
pub struct SidebarStack {
    container: GtkBox,
    notebook: adw::TabView,
    pages: Vec<Arc<dyn SidebarPanel>>,
    active_context: SidebarContext,
}

impl SidebarStack {
    pub fn new() -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("sidebar-stack");
        container.set_vexpand(true);
        container.set_size_request(280, -1);

        let notebook = adw::TabView::new();
        notebook.set_vexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&notebook));
        scrolled.add_css_class("sidebar-scrolled");

        container.append(&scrolled);

        Self {
            container,
            notebook,
            pages: Vec::new(),
            active_context: SidebarContext::Writer,
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    pub fn register_panel(&mut self, panel: Arc<dyn SidebarPanel>) {
        let page = adw::TabPage::new(panel.widget());
        page.set_title(panel.title());
        if let Some(icon) = panel.icon() {
            page.set_icon(icon);
        }
        page.set_tooltip(panel.title());

        self.notebook.append(page);
        self.pages.push(panel);
    }

    pub fn set_context(&mut self, context: SidebarContext) {
        self.active_context = context;

        // Show/hide pages based on context
        for (i, page) in self.pages.iter().enumerate() {
            let should_show = match context {
                SidebarContext::Writer => matches!(page.context(), SidebarContext::Writer),
                SidebarContext::Calc => matches!(page.context(), SidebarContext::Calc),
                SidebarContext::Impress => matches!(page.context(), SidebarContext::Impress),
                SidebarContext::Pdf => matches!(page.context(), SidebarContext::Pdf),
            };

            if let Some(tab_page) = self.notebook.page(i as u32) {
                // Note: TabView doesn't have direct show/hide,
                // we manage by adding/removing or using a stack approach
            }
        }

        // Notify panels
        for page in &self.pages {
            page.on_context_change(context);
        }
    }

    pub fn active_context(&self) -> SidebarContext {
        self.active_context
    }
}

impl Default for SidebarStack {
    fn default() -> Self {
        Self::new()
    }
}

/// ============ Writer Sidebar: Estilos ============
pub struct WriterSidebar {
    container: GtkBox,
    styles_list: gtk4::ListBox,
    style_items: Vec<StyleItem>,
}

struct StyleItem {
    name: String,
    row: adw::ActionRow,
    is_paragraph: bool,
}

impl WriterSidebar {
    pub fn new() -> Self {
        let container = GtkBox::new(Orientation::Vertical, 8);
        container.add_css_class("sidebar-panel");
        container.set_margin_top(12);
        container.set_margin_bottom(12);
        container.set_margin_start(12);
        container.set_margin_end(12);

        // Header
        let header = GtkBox::new(Orientation::Horizontal, 8);
        let icon = gtk4::Image::from_icon_name("format-text-style-symbolic");
        let label = Label::new(Some("Estilos"));
        label.add_css_class("heading");
        header.append(&icon);
        header.append(&label);
        container.append(&header);

        // Search entry
        let search = gtk4::SearchEntry::new();
        search.set_placeholder_text(Some("Buscar estilo…"));
        search.add_css_class("sidebar-search");
        container.append(&search);

        // Styles list
        let list = gtk4::ListBox::new();
        list.add_css_class("sidebar-list");
        list.set_selection_mode(gtk4::SelectionMode::Single);
        list.set_vexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&list));
        scrolled.set_vexpand(true);
        container.append(&scrolled);

        let mut sidebar = Self {
            container,
            styles_list: list,
            style_items: Vec::new(),
        };
        sidebar.populate_default_styles();
        sidebar
    }

    fn populate_default_styles(&mut self) {
        // Heading styles
        let headings = vec![
            ("Título", "heading-1", true),
            ("Subtítulo 1", "heading-2", true),
            ("Subtítulo 2", "heading-3", true),
            ("Subtítulo 3", "heading-4", true),
        ];

        for (name, icon, is_para) in headings {
            self.add_style(name, icon, is_para);
        }

        // Separator
        self.add_separator();

        // Paragraph styles
        let paragraphs = vec![
            ("Texto normal", "format-justify-fill", true),
            ("Cita", "format-quote-symbolic", true),
            ("Código", "text-x-script", true),
            ("Lista viñetas", "format-list-bulleted-symbolic", true),
            ("Lista numerada", "format-list-numbered-symbolic", true),
        ];

        for (name, icon, is_para) in paragraphs {
            self.add_style(name, icon, is_para);
        }

        // Separator
        self.add_separator();

        // Character styles
        let label = Label::new(Some("Estilos de carácter"));
        label.add_css_class("caption-heading");
        label.set_halign(gtk4::Align::Start);
        label.set_margin_top(8);
        self.styles_list.append(&label);

        let chars = vec![
            ("Énfasis", "format-text-italic-symbolic", false),
            ("Fuerte", "format-text-bold-symbolic", false),
            ("Código en línea", "text-x-script", false),
            ("Enlace", "insert-link-symbolic", false),
        ];

        for (name, icon, is_para) in chars {
            self.add_style(name, icon, is_para);
        }
    }

    fn add_style(&mut self, name: &str, icon: &str, is_paragraph: bool) {
        let row = adw::ActionRow::new();
        row.set_title(name);
        row.set_icon_name(icon);
        row.set_activatable(true);
        row.add_css_class("style-row");

        if is_paragraph {
            row.add_css_class("paragraph-style");
        } else {
            row.add_css_class("character-style");
        }

        let item = StyleItem {
            name: name.to_string(),
            row: row.clone(),
            is_paragraph,
        };
        self.style_items.push(item);
        self.styles_list.append(&row);
    }

    fn add_separator(&self) {
        let sep = gtk4::Separator::new(Orientation::Horizontal);
        sep.add_css_class("sidebar-separator");
        self.styles_list.append(&sep);
    }

    pub fn connect_style_activated<F>(&self, f: F)
    where F: Fn(&str, bool) + 'static {
        self.styles_list.connect_row_activated(move |_, row| {
            if let Some(action_row) = row.downcast_ref::<adw::ActionRow>() {
                let title = action_row.title();
                let is_para = action_row.has_css_class("paragraph-style");
                f(&title, is_para);
            }
        });
    }
}

impl SidebarPanel for WriterSidebar {
    fn id(&self) -> &str { "writer-styles" }
    fn title(&self) -> &str { "Estilos" }
    fn icon(&self) -> Option<&str> { Some("format-text-style-symbolic") }
    fn widget(&self) -> &Widget { self.container.upcast_ref() }
    fn context(&self) -> SidebarContext { SidebarContext::Writer }
}

/// ============ Calc Sidebar: Formato celdas ============
pub struct CalcSidebar {
    container: GtkBox,
    // Tabs: Número, Alineación, Fuente, Borde, Relleno, Protección
}

impl CalcSidebar {
    pub fn new() -> Self {
        let container = GtkBox::new(Orientation::Vertical, 8);
        container.add_css_class("sidebar-panel");
        container.set_margin_top(12);
        container.set_margin_bottom(12);
        container.set_margin_start(12);
        container.set_margin_end(12);

        let header = GtkBox::new(Orientation::Horizontal, 8);
        let icon = gtk4::Image::from_icon_name("view-grid-symbolic");
        let label = Label::new(Some("Formato de celdas"));
        label.add_css_class("heading");
        header.append(&icon);
        header.append(&label);
        container.append(&header);

        let notebook = adw::TabView::new();
        notebook.set_vexpand(true);

        // Tab: Número
        let number_page = Self::create_number_tab();
        let np = adw::TabPage::new(&number_page);
        np.set_title("Número");
        np.set_icon("format-number-symbolic");
        notebook.append(np);

        // Tab: Alineación
        let align_page = Self::create_alignment_tab();
        let ap = adw::TabPage::new(&align_page);
        ap.set_title("Alineación");
        ap.set_icon("format-justify-center-symbolic");
        notebook.append(ap);

        // Tab: Fuente
        let font_page = Self::create_font_tab();
        let fp = adw::TabPage::new(&font_page);
        fp.set_title("Fuente");
        fp.set_icon("format-text-symbolic");
        notebook.append(fp);

        // Tab: Bordes
        let border_page = Self::create_border_tab();
        let bp = adw::TabPage::new(&border_page);
        bp.set_title("Bordes");
        bp.set_icon("format-stroke-color-symbolic");
        notebook.append(bp);

        // Tab: Relleno
        let fill_page = Self::create_fill_tab();
        let filp = adw::TabPage::new(&fill_page);
        filp.set_title("Relleno");
        filp.set_icon("format-fill-color-symbolic");
        notebook.append(filp);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&notebook));
        container.append(&scrolled);

        Self { container }
    }

    fn create_number_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        let categories = vec![
            ("General", "General"),
            ("Número", "Number"),
            ("Moneda", "Currency"),
            ("Contabilidad", "Accounting"),
            ("Fecha", "Date"),
            ("Hora", "Time"),
            ("Porcentaje", "Percentage"),
            ("Fracción", "Fraction"),
            ("Científico", "Scientific"),
            ("Texto", "Text"),
            ("Especial", "Special"),
            ("Personalizado", "Custom"),
        ];

        for (label, _value) in categories {
            let row = adw::ActionRow::new();
            row.set_title(label);
            row.set_subtitle("Formato de ejemplo");
            box_.append(&row);
        }
        box_
    }

    fn create_alignment_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        // Horizontal
        let hbox = GtkBox::new(Orientation::Horizontal, 12);
        hbox.append(&Label::new(Some("Horizontal:")));
        let hcombo = gtk4::ComboBoxText::new();
        for opt in ["General", "Izquierda", "Centro", "Derecha", "Relleno", "Justificar", "Centrar selección"] {
            hcombo.append_text(opt);
        }
        hcombo.set_active(0);
        hbox.append(&hcombo);
        box_.append(&hbox);

        // Vertical
        let vbox = GtkBox::new(Orientation::Horizontal, 12);
        vbox.append(&Label::new(Some("Vertical:")));
        let vcombo = gtk4::ComboBoxText::new();
        for opt in ["Arriba", "Centro", "Abajo", "Justificar", "Distribuido"] {
            vcombo.append_text(opt);
        }
        vcombo.set_active(1);
        vbox.append(&vcombo);
        box_.append(&vbox);

        // Orientación
        let orient = GtkBox::new(Orientation::Horizontal, 12);
        orient.append(&Label::new(Some("Orientación:")));
        let spin = gtk4::SpinButton::new_with_range(-90.0, 90.0, 1.0);
        spin.set_value(0.0);
        orient.append(&spin);
        box_.append(&orient);

        // Opciones
        let wrap = gtk4::CheckButton::with_label("Ajustar texto automáticamente");
        box_.append(&wrap);
        let shrink = gtk4::CheckButton::with_label("Reducir para ajustar");
        box_.append(&shrink);
        let merge = gtk4::CheckButton::with_label("Combinar celdas");
        box_.append(&merge);

        box_
    }

    fn create_font_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        let font_row = adw::ActionRow::new();
        font_row.set_title("Fuente");
        let font_btn = gtk4::FontButton::new();
        font_row.add_suffix(&font_btn);
        box_.append(&font_row);

        let style_row = adw::ActionRow::new();
        style_row.set_title("Estilo");
        let style_combo = gtk4::ComboBoxText::new();
        for s in ["Regular", "Cursiva", "Negrita", "Negrita cursiva"] {
            style_combo.append_text(s);
        }
        style_combo.set_active(0);
        style_row.add_suffix(&style_combo);
        box_.append(&style_row);

        let size_row = adw::ActionRow::new();
        size_row.set_title("Tamaño");
        let size_spin = gtk4::SpinButton::new_with_range(6.0, 72.0, 1.0);
        size_spin.set_value(11.0);
        size_row.add_suffix(&size_spin);
        box_.append(&size_row);

        let color_row = adw::ActionRow::new();
        color_row.set_title("Color");
        let color_btn = gtk4::ColorButton::new();
        color_row.add_suffix(&color_btn);
        box_.append(&color_row);

        let effects_box = GtkBox::new(Orientation::Vertical, 6);
        for label in ["Subrayado", "Tachado", "Superíndice", "Subíndice"] {
            effects_box.append(&gtk4::CheckButton::with_label(label));
        }
        box_.append(&effects_box);

        box_
    }

    fn create_border_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        // Presets
        let presets = GtkBox::new(Orientation::Horizontal, 6);
        for name in ["Ninguno", "Contorno", "Interior", "Todo"] {
            let btn = gtk4::Button::new();
            btn.set_label(name);
            btn.add_css_class("border-preset");
            presets.append(&btn);
        }
        box_.append(&presets);

        // Line style
        let line_box = GtkBox::new(Orientation::Horizontal, 12);
        line_box.append(&Label::new(Some("Estilo:")));
        let line_combo = gtk4::ComboBoxText::new();
        for s in ["Ninguno", "Fino", "Medio", "Grueso", "Doble", "Punteado", "Rayado"] {
            line_combo.append_text(s);
        }
        line_combo.set_active(0);
        line_box.append(&line_combo);
        box_.append(&line_box);

        // Color
        let color_box = GtkBox::new(Orientation::Horizontal, 12);
        color_box.append(&Label::new(Some("Color:")));
        let color_btn = gtk4::ColorButton::new();
        color_box.append(&color_btn);
        box_.append(&color_box);

        box_
    }

    fn create_fill_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        let pattern_box = GtkBox::new(Orientation::Horizontal, 12);
        pattern_box.append(&Label::new(Some("Patrón:")));
        let pattern_combo = gtk4::ComboBoxText::new();
        for p in ["Ninguno", "Sólido", "50%", "75%", "25%", "Horizontal", "Vertical", "Diagonal ↓", "Diagonal ↑", "Cuadrícula", "Trellis", "Puntos"] {
            pattern_combo.append_text(p);
        }
        pattern_combo.set_active(0);
        pattern_box.append(&pattern_combo);
        box_.append(&pattern_box);

        let fg_box = GtkBox::new(Orientation::Horizontal, 12);
        fg_box.append(&Label::new(Some("Color frontal:")));
        let fg_btn = gtk4::ColorButton::new();
        fg_box.append(&fg_btn);
        box_.append(&fg_box);

        let bg_box = GtkBox::new(Orientation::Horizontal, 12);
        bg_box.append(&Label::new(Some("Color fondo:")));
        let bg_btn = gtk4::ColorButton::new();
        bg_box.append(&bg_btn);
        box_.append(&bg_box);

        box_
    }
}

impl SidebarPanel for CalcSidebar {
    fn id(&self) -> &str { "calc-format" }
    fn title(&self) -> &str { "Celdas" }
    fn icon(&self) -> Option<&str> { Some("view-grid-symbolic") }
    fn widget(&self) -> &Widget { self.container.upcast_ref() }
    fn context(&self) -> SidebarContext { SidebarContext::Calc }
}

/// ============ Impress Sidebar: Propiedades + Capas ============
pub struct ImpressSidebar {
    container: GtkBox,
}

impl ImpressSidebar {
    pub fn new() -> Self {
        let container = GtkBox::new(Orientation::Vertical, 8);
        container.add_css_class("sidebar-panel");
        container.set_margin_top(12);
        container.set_margin_bottom(12);
        container.set_margin_start(12);
        container.set_margin_end(12);

        let notebook = adw::TabView::new();
        notebook.set_vexpand(true);

        // Tab: Propiedades
        let props = Self::create_properties_tab();
        let pp = adw::TabPage::new(&props);
        pp.set_title("Propiedades");
        pp.set_icon("object-properties-symbolic");
        notebook.append(pp);

        // Tab: Capas/Objetos
        let layers = Self::create_layers_tab();
        let lp = adw::TabPage::new(&layers);
        lp.set_title("Capas");
        lp.set_icon("view-layers-symbolic");
        notebook.append(lp);

        // Tab: Animaciones
        let anim = Self::create_animations_tab();
        let ap = adw::TabPage::new(&anim);
        ap.set_title("Animaciones");
        ap.set_icon("view-animation-symbolic");
        notebook.append(ap);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&notebook));
        container.append(&scrolled);

        Self { container }
    }

    fn create_properties_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        // Posición y tamaño
        let pos_group = adw::PreferencesGroup::new();
        pos_group.set_title("Posición y tamaño");

        let x_row = adw::ActionRow::new();
        x_row.set_title("X");
        let x_spin = gtk4::SpinButton::new_with_range(0.0, 10000.0, 0.1);
        x_spin.set_value(100.0);
        x_row.add_suffix(&x_spin);
        pos_group.add(&x_row);

        let y_row = adw::ActionRow::new();
        y_row.set_title("Y");
        let y_spin = gtk4::SpinButton::new_with_range(0.0, 10000.0, 0.1);
        y_spin.set_value(100.0);
        y_row.add_suffix(&y_spin);
        pos_group.add(&y_row);

        let w_row = adw::ActionRow::new();
        w_row.set_title("Ancho");
        let w_spin = gtk4::SpinButton::new_with_range(1.0, 10000.0, 0.1);
        w_spin.set_value(200.0);
        w_row.add_suffix(&w_spin);
        pos_group.add(&w_row);

        let h_row = adw::ActionRow::new();
        h_row.set_title("Alto");
        let h_spin = gtk4::SpinButton::new_with_range(1.0, 10000.0, 0.1);
        h_spin.set_value(100.0);
        h_row.add_suffix(&h_spin);
        pos_group.add(&h_row);

        let rot_row = adw::ActionRow::new();
        rot_row.set_title("Rotación");
        let rot_spin = gtk4::SpinButton::new_with_range(-360.0, 360.0, 1.0);
        rot_spin.set_value(0.0);
        rot_row.add_suffix(&rot_spin);
        pos_group.add(&rot_row);

        box_.append(&pos_group);

        // Apariencia
        let app_group = adw::PreferencesGroup::new();
        app_group.set_title("Apariencia");

        let fill_row = adw::ActionRow::new();
        fill_row.set_title("Relleno");
        let fill_btn = gtk4::ColorButton::new();
        fill_row.add_suffix(&fill_btn);
        app_group.add(&fill_row);

        let stroke_row = adw::ActionRow::new();
        stroke_row.set_title("Contorno");
        let stroke_btn = gtk4::ColorButton::new();
        stroke_row.add_suffix(&stroke_btn);
        app_group.add(&stroke_row);

        let width_row = adw::ActionRow::new();
        width_row.set_title("Grosor línea");
        let width_spin = gtk4::SpinButton::new_with_range(0.0, 50.0, 0.5);
        width_spin.set_value(1.0);
        width_row.add_suffix(&width_spin);
        app_group.add(&width_row);

        box_.append(&app_group);

        box_
    }

    fn create_layers_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 8);
        box_.set_margin_top(8);
        box_.set_margin_start(8);
        box_.set_margin_end(8);

        let list = gtk4::ListBox::new();
        list.add_css_class("layers-list");
        list.set_selection_mode(gtk4::SelectionMode::Single);
        list.set_vexpand(true);

        // Placeholder objects
        for i in 1..=5 {
            let row = adw::ActionRow::new();
            row.set_title(&format!("Objeto {}", i));
            row.set_icon_name("shape-rectangle-symbolic");
            row.set_activatable(true);
            list.append(&row);
        }

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&list));
        scrolled.set_vexpand(true);
        box_.append(&scrolled);

        // Controls
        let controls = GtkBox::new(Orientation::Horizontal, 6);
        controls.set_margin_top(8);
        for (label, icon) in [
            ("Subir", "go-up-symbolic"),
            ("Bajar", "go-down-symbolic"),
            ("Al frente", "go-top-symbolic"),
            ("Al fondo", "go-bottom-symbolic"),
            ("Bloquear", "object-locked-symbolic"),
            ("Ocultar", "view-hidden-symbolic"),
        ] {
            let btn = gtk4::Button::from_icon_name(icon);
            btn.set_tooltip_text(Some(label));
            btn.add_css_class("flat");
            controls.append(&btn);
        }
        box_.append(&controls);

        box_
    }

    fn create_animations_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 12);
        box_.set_margin_top(12);
        box_.set_margin_start(12);
        box_.set_margin_end(12);

        let list = gtk4::ListBox::new();
        list.add_css_class("animation-list");
        list.set_vexpand(true);

        // Entrada
        let entry_group = adw::PreferencesGroup::new();
        entry_group.set_title("Entrada");
        for name in ["Desvanecer", "Aparecer", "Volador", "Flotar", "Pulsar", "Zoom"] {
            let row = adw::ActionRow::new();
            row.set_title(name);
            entry_group.add(&row);
        }
        box_.append(&entry_group);

        // Salida
        let exit_group = adw::PreferencesGroup::new();
        exit_group.set_title("Salida");
        for name in ["Desvanecer", "Desaparecer", "Volador", "Contraer"] {
            let row = adw::ActionRow::new();
            row.set_title(name);
            exit_group.add(&row);
        }
        box_.append(&exit_group);

        // Timing
        let timing = GtkBox::new(Orientation::Horizontal, 12);
        timing.append(&Label::new(Some("Inicio:")));
        let start_combo = gtk4::ComboBoxText::new();
        for s in ["Al clic", "Con anterior", "Después de anterior"] {
            start_combo.append_text(s);
        }
        timing.append(&start_combo);

        timing.append(&Label::new(Some("Duración:")));
        let dur_spin = gtk4::SpinButton::new_with_range(0.1, 60.0, 0.1);
        dur_spin.set_value(1.0);
        timing.append(&dur_spin);
        box_.append(&timing);

        box_
    }
}

impl SidebarPanel for ImpressSidebar {
    fn id(&self) -> &str { "impress-props" }
    fn title(&self) -> &str { "Propiedades" }
    fn icon(&self) -> Option<&str> { Some("object-properties-symbolic") }
    fn widget(&self) -> &Widget { self.container.upcast_ref() }
    fn context(&self) -> SidebarContext { SidebarContext::Impress }
}

/// ============ PDF Sidebar: Miniaturas + Anotaciones ============
pub struct PdfSidebar {
    container: GtkBox,
}

impl PdfSidebar {
    pub fn new() -> Self {
        let container = GtkBox::new(Orientation::Vertical, 8);
        container.add_css_class("sidebar-panel");
        container.set_margin_top(8);
        container.set_margin_bottom(8);
        container.set_margin_start(8);
        container.set_margin_end(8);

        let notebook = adw::TabView::new();
        notebook.set_vexpand(true);

        // Tab: Miniaturas
        let thumbs = Self::create_thumbnails_tab();
        let tp = adw::TabPage::new(&thumbs);
        tp.set_title("Páginas");
        tp.set_icon("view-page-symbolic");
        notebook.append(tp);

        // Tab: Anotaciones
        let annots = Self::create_annotations_tab();
        let ap = adw::TabPage::new(&annots);
        ap.set_title("Anotaciones");
        ap.set_icon("text-x-generic-symbolic");
        notebook.append(ap);

        // Tab: Marcadores
        let marks = Self::create_bookmarks_tab();
        let mp = adw::TabPage::new(&marks);
        mp.set_title("Marcadores");
        mp.set_icon("bookmark-symbolic");
        notebook.append(mp);

        // Tab: Adjuntos
        let attach = Self::create_attachments_tab();
        let atp = adw::TabPage::new(&attach);
        atp.set_title("Adjuntos");
        atp.set_icon("mail-attachment-symbolic");
        notebook.append(atp);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&notebook));
        container.append(&scrolled);

        Self { container }
    }

    fn create_thumbnails_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 4);
        box_.set_margin_top(4);
        box_.set_margin_start(4);
        box_.set_margin_end(4);

        let list = gtk4::ListBox::new();
        list.add_css_class("thumbnail-list");
        list.set_selection_mode(gtk4::SelectionMode::Multiple);
        list.set_vexpand(true);

        // Placeholder thumbnails
        for i in 1..=10 {
            let row = adw::ActionRow::new();
            row.set_title(&format!("Página {}", i));
            row.set_subtitle("210 × 297 mm");
            let thumb = gtk4::Picture::new();
            thumb.set_content_fit(gtk4::ContentFit::Cover);
            thumb.set_size_request(60, 85);
            row.add_prefix(&thumb);
            row.set_activatable(true);
            list.append(&row);
        }

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&list));
        scrolled.set_vexpand(true);
        box_.append(&scrolled);

        box_
    }

    fn create_annotations_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 8);
        box_.set_margin_top(8);
        box_.set_margin_start(8);
        box_.set_margin_end(8);

        let list = gtk4::ListBox::new();
        list.add_css_class("annotation-list");
        list.set_vexpand(true);

        let types = ["Resaltar", "Subrayar", "Tachar", "Nota", "Forma libre", "Sello", "Adjunto"];
        for t in types {
            let row = adw::ActionRow::new();
            row.set_title(t);
            row.set_activatable(true);
            list.append(&row);
        }

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&list));
        scrolled.set_vexpand(true);
        box_.append(&scrolled);

        box_
    }

    fn create_bookmarks_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 4);
        box_.set_margin_top(4);
        box_.set_margin_start(4);
        box_.set_margin_end(4);

        let tree = gtk4::TreeView::new();
        tree.set_headers_visible(false);
        tree.set_vexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_child(Some(&tree));
        scrolled.set_vexpand(true);
        box_.append(&scrolled);

        box_
    }

    fn create_attachments_tab() -> GtkBox {
        let box_ = GtkBox::new(Orientation::Vertical, 8);
        box_.set_margin_top(8);
        box_.set_margin_start(8);
        box_.set_margin_end(8);

        let label = Label::new(Some("Sin adjuntos"));
        label.add_css_class("dim-label");
        label.set_halign(gtk4::Align::Center);
        label.set_valign(gtk4::Align::Center);
        label.set_vexpand(true);
        box_.append(&label);

        box_
    }
}

impl SidebarPanel for PdfSidebar {
    fn id(&self) -> &str { "pdf-thumbs" }
    fn title(&self) -> &str { "Páginas" }
    fn icon(&self) -> Option<&str> { Some("view-page-symbolic") }
    fn widget(&self) -> &Widget { self.container.upcast_ref() }
    fn context(&self) -> SidebarContext { SidebarContext::Pdf }
}