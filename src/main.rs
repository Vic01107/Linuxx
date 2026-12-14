use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow};
use std::sync::Arc;

mod app;
mod core;
mod modules;
mod ui;

use app::{AppModel, AppView, AppController};
use core::TabId;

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

    // Also add with app. prefix for menu
    let quit_action_app = gio::SimpleAction::new("app.quit", None);
    quit_action_app.connect_activate(|_action, _param| {
        Application::default().unwrap().quit();
    });
    app.add_action(&quit_action_app);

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

    // Also add with app. prefix for menu
    let new_document_action_app = gio::SimpleAction::new("app.new-document", None);
    new_document_action_app.connect_activate(|action, _param| {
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
    app.add_action(&new_document_action_app);

    let open_action = gio::SimpleAction::new("open", None);
    open_action.connect_activate(|_action, _param| {
        // TODO: Show file picker
    });
    app.add_action(&open_action);

    // Also add with app. prefix for menu
    let open_action_app = gio::SimpleAction::new("app.open", None);
    open_action_app.connect_activate(|_action, _param| {
        // TODO: Show file picker
    });
    app.add_action(&open_action_app);

    // Document actions (for File menu)
    let save_action = gio::SimpleAction::new("document.save", None);
    save_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    if let Some(page) = controller.view().selected_page() {
                        if let Some(tab_id) = page.data::<TabId>("tab-id") {
                            controller.save_document(tab_id);
                        }
                    }
                }
            }
        }
    });
    app.add_action(&save_action);

    let save_as_action = gio::SimpleAction::new("document.save-as", None);
    save_as_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    if let Some(page) = controller.view().selected_page() {
                        if let Some(tab_id) = page.data::<TabId>("tab-id") {
                            controller.save_document_as(tab_id);
                        }
                    }
                }
            }
        }
    });
    app.add_action(&save_as_action);

    let close_tab_action = gio::SimpleAction::new("document.close-tab", None);
    close_tab_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    if let Some(page) = controller.view().selected_page() {
                        if let Some(tab_id) = page.data::<TabId>("tab-id") {
                            controller.close_tab(tab_id);
                        }
                    }
                }
            }
        }
    });
    app.add_action(&close_tab_action);

    let recent_files_action = gio::SimpleAction::new("app.recent-files", None);
    recent_files_action.connect_activate(|_action, _param| {
        // TODO: Show recent files
    });
    app.add_action(&recent_files_action);

    // PDF Page Reorganization Actions
    let pdf_reorder_action = gio::SimpleAction::new("pdf-reorder", None);
    pdf_reorder_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_reorder();
                }
            }
        }
    });
    app.add_action(&pdf_reorder_action);

    let pdf_move_page_action = gio::SimpleAction::new("pdf-move-page", None);
    pdf_move_page_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_move_page();
                }
            }
        }
    });
    app.add_action(&pdf_move_page_action);

    let pdf_delete_pages_action = gio::SimpleAction::new("pdf-delete-pages", None);
    pdf_delete_pages_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_delete_pages();
                }
            }
        }
    });
    app.add_action(&pdf_delete_pages_action);

    let pdf_rotate_pages_action = gio::SimpleAction::new("pdf-rotate-pages", None);
    pdf_rotate_pages_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_rotate_pages();
                }
            }
        }
    });
    app.add_action(&pdf_rotate_pages_action);

    let pdf_insert_blank_action = gio::SimpleAction::new("pdf-insert-blank", None);
    pdf_insert_blank_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_insert_blank();
                }
            }
        }
    });
    app.add_action(&pdf_insert_blank_action);

    let pdf_extract_action = gio::SimpleAction::new("pdf-extract", None);
    pdf_extract_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_extract();
                }
            }
        }
    });
    app.add_action(&pdf_extract_action);

    let pdf_split_action = gio::SimpleAction::new("pdf-split", None);
    pdf_split_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_split();
                }
            }
        }
    });
    app.add_action(&pdf_split_action);

    // View actions
    let toggle_sidebar_action = gio::SimpleAction::new("view.toggle-sidebar", None);
    toggle_sidebar_action.connect_activate(|_action, _param| {
        // TODO: Toggle sidebar
    });
    app.add_action(&toggle_sidebar_action);

    let toggle_statusbar_action = gio::SimpleAction::new("view.toggle-statusbar", None);
    toggle_statusbar_action.connect_activate(|_action, _param| {
        // TODO: Toggle statusbar
    });
    app.add_action(&toggle_statusbar_action);

    let fullscreen_action = gio::SimpleAction::new("view.fullscreen", None);
    fullscreen_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                window.set_fullscreened(!window.is_fullscreened());
            }
        }
    });
    app.add_action(&fullscreen_action);

    let zoom_in_action = gio::SimpleAction::new("view.zoom-in", None);
    zoom_in_action.connect_activate(|_action, _param| {
        // TODO: Zoom in
    });
    app.add_action(&zoom_in_action);

    let zoom_out_action = gio::SimpleAction::new("view.zoom-out", None);
    zoom_out_action.connect_activate(|_action, _param| {
        // TODO: Zoom out
    });
    app.add_action(&zoom_out_action);

    let zoom_reset_action = gio::SimpleAction::new("view.zoom-reset", None);
    zoom_reset_action.connect_activate(|_action, _param| {
        // TODO: Reset zoom
    });
    app.add_action(&zoom_reset_action);

    // PDF Conversion Actions
    let pdf_convert_to_png_action = gio::SimpleAction::new("pdf-convert-to-png", None);
    pdf_convert_to_png_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_convert_to_image(crate::modules::pdf::conversion::ConversionFormat::Png);
                }
            }
        }
    });
    app.add_action(&pdf_convert_to_png_action);

    let pdf_convert_to_jpeg_action = gio::SimpleAction::new("pdf-convert-to-jpeg", None);
    pdf_convert_to_jpeg_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_convert_to_image(crate::modules::pdf::conversion::ConversionFormat::Jpeg);
                }
            }
        }
    });
    app.add_action(&pdf_convert_to_jpeg_action);

    let pdf_convert_to_tiff_action = gio::SimpleAction::new("pdf-convert-to-tiff", None);
    pdf_convert_to_tiff_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_convert_to_image(crate::modules::pdf::conversion::ConversionFormat::Tiff);
                }
            }
        }
    });
    app.add_action(&pdf_convert_to_tiff_action);

    let pdf_convert_to_txt_action = gio::SimpleAction::new("pdf-convert-to-txt", None);
    pdf_convert_to_txt_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_convert_to_text();
                }
            }
        }
    });
    app.add_action(&pdf_convert_to_txt_action);

    let pdf_convert_to_json_action = gio::SimpleAction::new("pdf-convert-to-json", None);
    pdf_convert_to_json_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_convert_to_json();
                }
            }
        }
    });
    app.add_action(&pdf_convert_to_json_action);

    #[cfg(feature = "docx")]
    {
        let pdf_convert_to_docx_action = gio::SimpleAction::new("pdf-convert-to-docx", None);
        pdf_convert_to_docx_action.connect_activate(|_action, _param| {
            if let Some(app) = Application::default() {
                if let Some(window) = app.active_window() {
                    if let Some(controller) = window
                        .downcast_ref::<ApplicationWindow>()
                        .and_then(|w| w.data::<AppController>("controller"))
                    {
                        controller.handle_pdf_convert_to_docx();
                    }
                }
            }
        });
        app.add_action(&pdf_convert_to_docx_action);

        let pdf_convert_from_docx_action = gio::SimpleAction::new("pdf-convert-from-docx", None);
        pdf_convert_from_docx_action.connect_activate(|_action, _param| {
            if let Some(app) = Application::default() {
                if let Some(window) = app.active_window() {
                    if let Some(controller) = window
                        .downcast_ref::<ApplicationWindow>()
                        .and_then(|w| w.data::<AppController>("controller"))
                    {
                        controller.handle_pdf_convert_from_docx();
                    }
                }
            }
        });
        app.add_action(&pdf_convert_from_docx_action);
    }

    #[cfg(feature = "pptx")]
    {
        let pdf_convert_from_pptx_action = gio::SimpleAction::new("pdf-convert-from-pptx", None);
        pdf_convert_from_pptx_action.connect_activate(|_action, _param| {
            if let Some(app) = Application::default() {
                if let Some(window) = app.active_window() {
                    if let Some(controller) = window
                        .downcast_ref::<ApplicationWindow>()
                        .and_then(|w| w.data::<AppController>("controller"))
                    {
                        controller.handle_pdf_convert_from_pptx();
                    }
                }
            }
        });
        app.add_action(&pdf_convert_from_pptx_action);
    }

    #[cfg(feature = "xlsx")]
    {
        let pdf_convert_from_xlsx_action = gio::SimpleAction::new("pdf-convert-from-xlsx", None);
        pdf_convert_from_xlsx_action.connect_activate(|_action, _param| {
            if let Some(app) = Application::default() {
                if let Some(window) = app.active_window() {
                    if let Some(controller) = window
                        .downcast_ref::<ApplicationWindow>()
                        .and_then(|w| w.data::<AppController>("controller"))
                    {
                        controller.handle_pdf_convert_from_xlsx();
                    }
                }
            }
        });
        app.add_action(&pdf_convert_from_xlsx_action);
    }

    let pdf_convert_from_images_action = gio::SimpleAction::new("pdf-convert-from-images", None);
    pdf_convert_from_images_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_convert_from_images();
                }
            }
        }
    });
    app.add_action(&pdf_convert_from_images_action);

    #[cfg(feature = "ocr")]
    {
        let pdf_ocr_action = gio::SimpleAction::new("pdf-ocr", None);
        pdf_ocr_action.connect_activate(|_action, _param| {
            if let Some(app) = Application::default() {
                if let Some(window) = app.active_window() {
                    if let Some(controller) = window
                        .downcast_ref::<ApplicationWindow>()
                        .and_then(|w| w.data::<AppController>("controller"))
                    {
                        controller.handle_pdf_ocr();
                    }
                }
            }
        });
        app.add_action(&pdf_ocr_action);
    }

    // PDF Compress
    let pdf_compress_action = gio::SimpleAction::new("pdf-compress", None);
    pdf_compress_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_compress();
                }
            }
        }
    });
    app.add_action(&pdf_compress_action);

    // PDF Merge
    let pdf_merge_action = gio::SimpleAction::new("pdf-merge", None);
    pdf_merge_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    controller.handle_pdf_merge();
                }
            }
        }
    });
    app.add_action(&pdf_merge_action);

    // Export as PDF (for Writer, Calc, Impress)
    let export_pdf_action = gio::SimpleAction::new("export-pdf", None);
    export_pdf_action.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    if let Some(page) = controller.view().selected_page() {
                        if let Some(tab_id) = page.data::<TabId>("tab-id") {
                            controller.export_pdf(tab_id);
                        }
                    }
                }
            }
        }
    });
    app.add_action(&export_pdf_action);

    // Also add with document. prefix for menu compatibility
    let export_pdf_action_doc = gio::SimpleAction::new("document.export-pdf", None);
    export_pdf_action_doc.connect_activate(|_action, _param| {
        if let Some(app) = Application::default() {
            if let Some(window) = app.active_window() {
                if let Some(controller) = window
                    .downcast_ref::<ApplicationWindow>()
                    .and_then(|w| w.data::<AppController>("controller"))
                {
                    if let Some(page) = controller.view().selected_page() {
                        if let Some(tab_id) = page.data::<TabId>("tab-id") {
                            controller.export_pdf(tab_id);
                        }
                    }
                }
            }
        }
    });
    app.add_action(&export_pdf_action_doc);

    // Help actions
    let shortcuts_action = gio::SimpleAction::new("help.shortcuts", None);
    shortcuts_action.connect_activate(|_action, _param| {
        // TODO: Show keyboard shortcuts
    });
    app.add_action(&shortcuts_action);

    let about_action = gio::SimpleAction::new("help.about", None);
    about_action.connect_activate(|_action, _param| {
        // TODO: Show about dialog
    });
    app.add_action(&about_action);
}