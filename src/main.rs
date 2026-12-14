use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow};
use std::sync::Arc;

mod app;
mod core;
mod modules;
mod ui;

use app::{AppModel, AppView, AppController};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize libadwaita (required for AdwApplication)
    adw::init()?;

    let application = Application::builder()
        .application_id("com.example.office-suite")
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    application.connect_startup(|app| {
        // Load CSS
        load_css();
        // Register actions
        setup_actions(app);
    });

    application.connect_activate(|app| {
        // Create MVC triad
        let model = Arc::new(AppModel::new());
        let view = AppView::new(app);
        let controller = AppController::new(Arc::clone(&model), view.clone());

        // Wire up
        view.set_controller(controller.clone());
        controller.initialize();

        // Present window
        view.present();
    });

    application.connect_open(|app, files, _hint| {
        // Handle files passed via command line or "Open with..."
        let model = Arc::new(AppModel::new());
        let view = AppView::new(app);
        let controller = AppController::new(Arc::clone(&model), view.clone());
        view.set_controller(controller.clone());
        controller.initialize();

        for file in files {
            if let Ok(path) = file.path() {
                controller.open_file(path);
            }
        }
        view.present();
    });

    application.run();
    Ok(())
}

fn load_css() {
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(include_str!("../resources/style.css"));
    gtk4::style_context_add_provider_for_display(
        &gdk4::Display::default().expect("No display"),
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn setup_actions(app: &Application) {
    // Global actions (File menu, etc.)
    let quit_action = gio::SimpleAction::new("quit", None);
    quit_action.connect_activate(|_action, _param| {
        Application::default().unwrap().quit();
    });
    app.add_action(&quit_action);

    let new_document_action = gio::SimpleAction::new("new-document", None);
    new_document_action.connect_activate(|action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.new_document();
                }
            }
        }
    });
    app.add_action(&new_document_action);

    let open_action = gio::SimpleAction::new("open", None);
    open_action.connect_activate(|_action, _param| {
        // TODO: Show file picker
    });
    app.add_action(&open_action);
}