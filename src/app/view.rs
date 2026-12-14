use crate::app::controller::AppController;
use crate::core::TabId;
use adw::prelude::*;
use adw::{ApplicationWindow, HeaderBar, TabView, TabPage, ToastOverlay};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, MenuButton, MenuItem, Orientation, ScrolledWindow, Separator};
use std::sync::Arc;

/// Main application view - single window with tabbed interface
pub struct AppView {
    window: ApplicationWindow,
    tab_view: TabView,
    header_bar: HeaderBar,
    toast_overlay: ToastOverlay,
    controller: Option<Arc<AppController>>,
    // Toolbar components
    file_menu: MenuButton,
    view_menu: MenuButton,
    help_menu: MenuButton,
}

impl AppView {
    pub fn new(app: &adw::Application) -> Self {
        // Create main window
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Office Suite")
            .default_width(1200)
            .default_height(800)
            .build();

        // Toast overlay for notifications
        let toast_overlay = ToastOverlay::new();
        window.set_content(Some(&toast_overlay));

        // Main vertical box
        let main_box = GtkBox::new(Orientation::Vertical, 0);
        toast_overlay.set_child(Some(&main_box));

        // Header bar with tabs
        let header_bar = HeaderBar::new();
        main_box.append(&header_bar);

        // Tab view (the notebook)
        let tab_view = TabView::new();
        tab_view.set_can_close_tabs(true);
        main_box.append(&tab_view);

        // Connect tab close request
        tab_view.connect_close_request(|tab_view, page| {
            if let Some(controller) = tab_view
                .ancestor::<ApplicationWindow>()
                .and_then(|w| w.data::<AppController>("controller"))
            {
                if let Some(tab_id) = page.data::<TabId>("tab-id") {
                    controller.close_tab(tab_id);
                }
            }
            glib::Propagation::Stop
        });

        // Build menus
        let file_menu = Self::create_file_menu();
        let view_menu = Self::create_view_menu();
        let help_menu = Self::create_help_menu();

        // Pack menus into header bar
        header_bar.pack_start(&file_menu);
        header_bar.pack_start(&view_menu);
        header_bar.pack_end(&help_menu);

        // Add new tab button to header
        let new_tab_btn = gtk4::Button::from_icon_name("tab-new-symbolic");
        new_tab_btn.set_tooltip_text(Some("New Document (Ctrl+N)"));
        new_tab_btn.add_css_class("flat");
        header_bar.pack_end(&new_tab_btn);

        let view = Self {
            window,
            tab_view,
            header_bar,
            toast_overlay,
            controller: None,
            file_menu,
            view_menu,
            help_menu,
        };

        // Connect new tab button
        let tab_view_clone = view.tab_view.clone();
        new_tab_btn.connect_clicked(move |_| {
            if let Some(controller) = tab_view_clone
                .ancestor::<ApplicationWindow>()
                .and_then(|w| w.data::<AppController>("controller"))
            {
                controller.new_document();
            }
        });

        view
    }

    fn create_file_menu() -> MenuButton {
        let menu_button = MenuButton::new();
        menu_button.set_label("File");
        menu_button.set_icon_name("document-open-symbolic");

        let menu = gio::Menu::new();
        menu.append(Some("New Document"), Some("app.new-document"));
        menu.append(Some("Open..."), Some("app.open"));
        menu.append(Some("Save"), Some("document.save"));
        menu.append(Some("Save As..."), Some("document.save-as"));
        menu.append(Some("Export as PDF"), Some("document.export-pdf"));
        menu.append_section(None, &{
            let section = gio::Menu::new();
            section.append(Some("Recent Files"), Some("app.recent-files"));
            section
        });
        menu.append(Some("Close Tab"), Some("document.close-tab"));
        menu.append(Some("Quit"), Some("app.quit"));

        menu_button.set_menu_model(Some(&menu));
        menu_button
    }

    fn create_view_menu() -> MenuButton {
        let menu_button = MenuButton::new();
        menu_button.set_label("View");
        menu_button.set_icon_name("view-fullscreen-symbolic");

        let menu = gio::Menu::new();
        menu.append(Some("Sidebar"), Some("view.toggle-sidebar"));
        menu.append(Some("Status Bar"), Some("view.toggle-statusbar"));
        menu.append(Some("Fullscreen"), Some("view.fullscreen"));
        menu.append(Some("Zoom In"), Some("view.zoom-in"));
        menu.append(Some("Zoom Out"), Some("view.zoom-out"));
        menu.append(Some("Reset Zoom"), Some("view.zoom-reset"));

        menu_button.set_menu_model(Some(&menu));
        menu_button
    }

    fn create_help_menu() -> MenuButton {
        let menu_button = MenuButton::new();
        menu_button.set_label("Help");
        menu_button.set_icon_name("help-about-symbolic");

        let menu = gio::Menu::new();
        menu.append(Some("Keyboard Shortcuts"), Some("help.shortcuts"));
        menu.append(Some("About"), Some("help.about"));

        menu_button.set_menu_model(Some(&menu));
        menu_button
    }

    pub fn window(&self) -> &ApplicationWindow {
        &self.window
    }

    pub fn tab_view(&self) -> &TabView {
        &self.tab_view
    }

    pub fn toast_overlay(&self) -> &ToastOverlay {
        &self.toast_overlay
    }

    pub fn set_controller(&mut self, controller: Arc<AppController>) {
        self.controller = Some(controller.clone());
        // Store controller in window for action callbacks
        self.window.set_data("controller", controller);
    }

    pub fn controller(&self) -> Option<&Arc<AppController>> {
        self.controller.as_ref()
    }

    /// Add a new tab with the given widget and title
    pub fn add_tab(&self, child: &impl IsA<gtk4::Widget>, title: &str, tab_id: TabId) -> TabPage {
        let page = TabPage::new(child);
        page.set_title(title);
        page.set_data("tab-id", tab_id);
        self.tab_view.append(&page);
        self.tab_view.set_selected_page(Some(&page));
        page
    }

    /// Remove a tab
    pub fn remove_tab(&self, page: &TabPage) {
        self.tab_view.close_page(page);
    }

    /// Get currently selected tab page
    pub fn selected_page(&self) -> Option<TabPage> {
        self.tab_view.selected_page()
    }

    /// Set selected tab by TabId
    pub fn select_tab(&self, tab_id: TabId) {
        for page in self.tab_view.pages() {
            if let Some(id) = page.data::<TabId>("tab-id") {
                if id == tab_id {
                    self.tab_view.set_selected_page(Some(&page));
                    break;
                }
            }
        }
    }

    /// Show a toast notification
    pub fn show_toast(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_timeout(3);
        self.toast_overlay.add_toast(toast);
    }

    /// Show an error toast
    pub fn show_error(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_timeout(5);
        toast.set_button_label("Dismiss");
        self.toast_overlay.add_toast(toast);
    }

    pub fn present(&self) {
        self.window.present();
    }
}

impl Clone for AppView {
    fn clone(&self) -> Self {
        Self {
            window: self.window.clone(),
            tab_view: self.tab_view.clone(),
            header_bar: self.header_bar.clone(),
            toast_overlay: self.toast_overlay.clone(),
            controller: self.controller.clone(),
            file_menu: self.file_menu.clone(),
            view_menu: self.view_menu.clone(),
            help_menu: self.help_menu.clone(),
        }
    }
}