use crate::modules::writer::controller::WriterController;
use crate::modules::writer::model::FormatType;
use adw::prelude::*;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation, ScrolledWindow, TextView, TextBuffer, Toolbar, ToolButton, Separator, ComboBoxText, SpinButton, Adjustment, ColorButton, EventControllerKey};
use gdk4::{ModifierType, Key};
use std::sync::Arc;

/// Writer view - rich text editing interface with full toolbar
pub struct WriterView {
    container: GtkBox,
    text_view: TextView,
    buffer: TextBuffer,
    controller: Option<Arc<WriterController>>,
    // Toolbar widgets for state updates
    font_combo: ComboBoxText,
    size_spin: SpinButton,
    bold_btn: ToolButton,
    italic_btn: ToolButton,
    underline_btn: ToolButton,
    strikethrough_btn: ToolButton,
    align_left_btn: ToolButton,
    align_center_btn: ToolButton,
    align_right_btn: ToolButton,
    align_justify_btn: ToolButton,
    bullet_btn: ToolButton,
    numbered_btn: ToolButton,
    fg_color_btn: ColorButton,
    bg_color_btn: ColorButton,
}

impl WriterView {
    pub fn new(controller: Arc<WriterController>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("writer-view");

        // Toolbar
        let (toolbar, font_combo, size_spin, bold_btn, italic_btn, underline_btn,
             strikethrough_btn, align_left_btn, align_center_btn, align_right_btn,
             align_justify_btn, bullet_btn, numbered_btn, fg_color_btn, bg_color_btn) =
            Self::create_toolbar();
        container.append(&toolbar);

        // Text view with scroll
        let scrolled = ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        scrolled.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

        // Use the model's buffer (shared)
        let model = controller.model();
        let buffer = model.buffer().clone();
        let text_view = TextView::new_with_buffer(&buffer);
        text_view.set_wrap_mode(gtk4::WrapMode::Word);
        text_view.set_monospace(false);
        text_view.set_left_margin(12);
        text_view.set_right_margin(12);
        text_view.set_top_margin(12);
        text_view.set_bottom_margin(12);
        text_view.set_accepts_tab(true);
        text_view.set_tabs(&pango::TabArray::new(1, true)); // Will be configured per paragraph

        scrolled.set_child(Some(&text_view));
        container.append(&scrolled);

        let view = Self {
            container,
            text_view,
            buffer,
            controller: Some(controller),
            font_combo,
            size_spin,
            bold_btn,
            italic_btn,
            underline_btn,
            strikethrough_btn,
            align_left_btn,
            align_center_btn,
            align_right_btn,
            align_justify_btn,
            bullet_btn,
            numbered_btn,
            fg_color_btn,
            bg_color_btn,
        };

        view.connect_signals();
        view.update_toolbar_state();
        view
    }

    fn create_toolbar() -> (Toolbar, ComboBoxText, SpinButton, ToolButton, ToolButton, ToolButton,
                            ToolButton, ToolButton, ToolButton, ToolButton, ToolButton,
                            ToolButton, ToolButton, ColorButton, ColorButton) {
        let toolbar = Toolbar::new();
        toolbar.add_css_class("writer-toolbar");

        // Font family combo
        let font_combo = ComboBoxText::new();
        for family in &[
            "Noto Serif", "Noto Sans", "DejaVu Serif", "DejaVu Sans",
            "Liberation Serif", "Liberation Sans", "FreeSerif", "FreeSans",
            "Arial", "Times New Roman", "Courier New", "Georgia", "Verdana"
        ] {
            font_combo.append_text(family);
        }
        font_combo.set_active_id(Some("0"));
        let font_item = gtk4::ToolItem::new();
        font_item.set_child(Some(&font_combo));
        toolbar.append(&font_item);

        // Font size spin
        let adj = Adjustment::new(12.0, 6.0, 72.0, 1.0, 2.0, 0.0);
        let size_spin = SpinButton::new(Some(&adj), 1.0, 1);
        size_spin.set_width_chars(4);
        let size_item = gtk4::ToolItem::new();
        size_item.set_child(Some(&size_spin));
        toolbar.append(&size_item);

        toolbar.append(&Separator::new());

        // Bold
        let bold_btn = ToolButton::new(Some("format-text-bold-symbolic"));
        bold_btn.set_tooltip_text(Some("Bold (Ctrl+B)"));
        toolbar.append(&bold_btn);

        // Italic
        let italic_btn = ToolButton::new(Some("format-text-italic-symbolic"));
        italic_btn.set_tooltip_text(Some("Italic (Ctrl+I)"));
        toolbar.append(&italic_btn);

        // Underline
        let underline_btn = ToolButton::new(Some("format-text-underline-symbolic"));
        underline_btn.set_tooltip_text(Some("Underline (Ctrl+U)"));
        toolbar.append(&underline_btn);

        // Strikethrough
        let strikethrough_btn = ToolButton::new(Some("format-text-strikethrough-symbolic"));
        strikethrough_btn.set_tooltip_text(Some("Strikethrough (Ctrl+Shift+X)"));
        toolbar.append(&strikethrough_btn);

        toolbar.append(&Separator::new());

        // Foreground color
        let fg_color_btn = ColorButton::new();
        fg_color_btn.set_title("Text Color");
        fg_color_btn.set_use_alpha(true);
        let fg_item = gtk4::ToolItem::new();
        fg_item.set_child(Some(&fg_color_btn));
        toolbar.append(&fg_item);

        // Background color
        let bg_color_btn = ColorButton::new();
        bg_color_btn.set_title("Highlight Color");
        bg_color_btn.set_use_alpha(true);
        let bg_item = gtk4::ToolItem::new();
        bg_item.set_child(Some(&bg_color_btn));
        toolbar.append(&bg_item);

        toolbar.append(&Separator::new());

        // Alignment
        let align_left_btn = ToolButton::new(Some("format-justify-left-symbolic"));
        align_left_btn.set_tooltip_text(Some("Align Left (Ctrl+L)"));
        toolbar.append(&align_left_btn);

        let align_center_btn = ToolButton::new(Some("format-justify-center-symbolic"));
        align_center_btn.set_tooltip_text(Some("Center (Ctrl+E)"));
        toolbar.append(&align_center_btn);

        let align_right_btn = ToolButton::new(Some("format-justify-right-symbolic"));
        align_right_btn.set_tooltip_text(Some("Align Right (Ctrl+R)"));
        toolbar.append(&align_right_btn);

        let align_justify_btn = ToolButton::new(Some("format-justify-fill-symbolic"));
        align_justify_btn.set_tooltip_text(Some("Justify (Ctrl+J)"));
        toolbar.append(&align_justify_btn);

        toolbar.append(&Separator::new());

        // Lists
        let bullet_btn = ToolButton::new(Some("format-list-bulleted-symbolic"));
        bullet_btn.set_tooltip_text(Some("Bullet List (Ctrl+Shift+8)"));
        toolbar.append(&bullet_btn);

        let numbered_btn = ToolButton::new(Some("format-list-numbered-symbolic"));
        numbered_btn.set_tooltip_text(Some("Numbered List (Ctrl+Shift+7)"));
        toolbar.append(&numbered_btn);

        toolbar.append(&Separator::new());

        // Undo/Redo
        let undo_btn = ToolButton::new(Some("edit-undo-symbolic"));
        undo_btn.set_tooltip_text(Some("Undo (Ctrl+Z)"));
        toolbar.append(&undo_btn);

        let redo_btn = ToolButton::new(Some("edit-redo-symbolic"));
        redo_btn.set_tooltip_text(Some("Redo (Ctrl+Shift+Z)"));
        toolbar.append(&redo_btn);

        (
            toolbar, font_combo, size_spin, bold_btn, italic_btn, underline_btn, strikethrough_btn,
            align_left_btn, align_center_btn, align_right_btn, align_justify_btn,
            bullet_btn, numbered_btn, fg_color_btn, bg_color_btn
        )
    }

    fn connect_signals(&self) {
        let controller = self.controller.clone().unwrap();
        let buffer = self.buffer.clone();
        let text_view = self.text_view.clone();

        // Buffer changed - debounced
        let controller_clone = controller.clone();
        buffer.connect_changed(move |buf| {
            controller_clone.on_text_changed(buf);
        });

        // Selection changed - update toolbar
        let view_clone = self.clone();
        buffer.connect_notify(Some("has-selection"), move |_, _| {
            view_clone.update_toolbar_state();
        });

        // Cursor moved
        text_view.connect_notify(Some("cursor-position"), move |_, _| {
            // Could update position indicator
        });

        // Toolbar signals
        let controller_clone = controller.clone();
        self.font_combo.connect_changed(move |combo| {
            if let Some(family) = combo.active_text() {
                controller_clone.apply_font_family(&family);
            }
        });

        let controller_clone = controller.clone();
        self.size_spin.connect_value_changed(move |spin| {
            controller_clone.apply_font_size(spin.value());
        });

        let controller_clone = controller.clone();
        self.bold_btn.connect_clicked(move |_| {
            controller_clone.toggle_format(FormatType::Bold);
        });

        let controller_clone = controller.clone();
        self.italic_btn.connect_clicked(move |_| {
            controller_clone.toggle_format(FormatType::Italic);
        });

        let controller_clone = controller.clone();
        self.underline_btn.connect_clicked(move |_| {
            controller_clone.toggle_format(FormatType::Underline);
        });

        let controller_clone = controller.clone();
        self.strikethrough_btn.connect_clicked(move |_| {
            controller_clone.toggle_format(FormatType::Strikethrough);
        });

        let controller_clone = controller.clone();
        self.align_left_btn.connect_clicked(move |_| {
            controller_clone.apply_alignment(gtk4::Justification::Left);
        });

        let controller_clone = controller.clone();
        self.align_center_btn.connect_clicked(move |_| {
            controller_clone.apply_alignment(gtk4::Justification::Center);
        });

        let controller_clone = controller.clone();
        self.align_right_btn.connect_clicked(move |_| {
            controller_clone.apply_alignment(gtk4::Justification::Right);
        });

        let controller_clone = controller.clone();
        self.align_justify_btn.connect_clicked(move |_| {
            controller_clone.apply_alignment(gtk4::Justification::Fill);
        });

        let controller_clone = controller.clone();
        self.bullet_btn.connect_clicked(move |_| {
            controller_clone.toggle_bullet_list();
        });

        let controller_clone = controller.clone();
        self.numbered_btn.connect_clicked(move |_| {
            controller_clone.toggle_numbered_list();
        });

        let controller_clone = controller.clone();
        self.fg_color_btn.connect_color_set(move |btn| {
            let color = btn.rgba();
            let css = format!("rgba({}, {}, {}, {})",
                (color.red() * 255.0) as u8,
                (color.green() * 255.0) as u8,
                (color.blue() * 255.0) as u8,
                color.alpha()
            );
            controller_clone.apply_foreground_color(&css);
        });

        let controller_clone = controller.clone();
        self.bg_color_btn.connect_color_set(move |btn| {
            let color = btn.rgba();
            let css = format!("rgba({}, {}, {}, {})",
                (color.red() * 255.0) as u8,
                (color.green() * 255.0) as u8,
                (color.blue() * 255.0) as u8,
                color.alpha()
            );
            controller_clone.apply_background_color(&css);
        });

        // Keyboard shortcuts via EventControllerKey
        let key_controller = EventControllerKey::new();
        let controller_clone = controller.clone();
        key_controller.connect_key_pressed(move |_, keyval, keycode, state| {
            controller_clone.handle_key_press(keyval, state)
        });
        let controller_clone = controller.clone();
        key_controller.connect_key_released(move |_, keyval, keycode, state| {
            controller_clone.handle_key_release(keyval, state);
            glib::Propagation::Proceed
        });
        self.text_view.add_controller(key_controller);

    }

    /// Update toolbar button states based on current selection
    pub fn update_toolbar_state(&self) {
        let (start, end) = self.get_selection_bounds();

        // Check format tags
        self.update_tag_button(&self.bold_btn, "bold", &start, &end);
        self.update_tag_button(&self.italic_btn, "italic", &start, &end);
        self.update_tag_button(&self.underline_btn, "underline", &start, &end);
        self.update_tag_button(&self.strikethrough_btn, "strikethrough", &start, &end);

        // Alignment (check paragraph tags)
        self.update_alignment_buttons(&start, &end);

        // List buttons
        self.update_tag_button(&self.bullet_btn, "list-bullet", &start, &end);
        self.update_tag_button(&self.numbered_btn, "list-numbered", &start, &end);

        // Font family/size - get from first character
        self.update_font_controls(&start);
    }

    fn update_tag_button(&self, btn: &ToolButton, tag_name: &str, start: &gtk4::TextIter, end: &gtk4::TextIter) {
        let has_tag = self.buffer.tag_table()
            .lookup(tag_name)
            .map(|tag| {
                // Check if entire selection has the tag
                let mut iter = start.clone();
                let mut all_have = true;
                while iter < *end {
                    if !iter.has_tag(&tag) {
                        all_have = false;
                        break;
                    }
                    if !iter.forward_char() { break; }
                }
                all_have
            })
            .unwrap_or(false);

        btn.set_active(has_tag);
    }

    fn update_alignment_buttons(&self, start: &gtk4::TextIter, end: &gtk4::TextIter) {
        let alignments = [
            (gtk4::Justification::Left, &self.align_left_btn),
            (gtk4::Justification::Center, &self.align_center_btn),
            (gtk4::Justification::Right, &self.align_right_btn),
            (gtk4::Justification::Fill, &self.align_justify_btn),
        ];

        for (align, btn) in alignments {
            let tag_name = match align {
                gtk4::Justification::Left => "align-left",
                gtk4::Justification::Center => "align-center",
                gtk4::Justification::Right => "align-right",
                gtk4::Justification::Fill => "align-justify",
            };
            self.update_tag_button(btn, tag_name, start, end);
        }
    }

    fn update_font_controls(&self, start: &gtk4::TextIter) {
        // Get font family from first char
        let tags = start.tags();
        for tag in tags {
            if let Some(name) = tag.name() {
                if name.starts_with("font-") {
                    let family = &name[5..].replace('-', " ");
                    if let Some(idx) = self.font_combo.get_model().and_then(|m| {
                        (0..m.n_items()).find(|&i| m.item(i).and_then(|o| o.downcast_ref::<gtk4::StringObject>()).map(|s| s.as_str()) == Some(family))
                    }) {
                        self.font_combo.set_active(Some(idx as u32));
                    }
                    break;
                }
            }
        }

        // Get font size
        for tag in tags {
            if let Some(name) = tag.name() {
                if name.starts_with("size-") {
                    if let Ok(size) = name[5..].parse::<f64>() {
                        self.size_spin.set_value(size);
                    }
                    break;
                }
            }
        }
    }

    fn get_selection_bounds(&self) -> (gtk4::TextIter, gtk4::TextIter) {
        if self.buffer.has_selection() {
            self.buffer.selection_bounds()
        } else {
            let cursor = self.buffer.insert_mark().get_iter();
            (cursor.clone(), cursor)
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.container
    }

    pub fn buffer(&self) -> &TextBuffer {
        &self.buffer
    }

    pub fn text_view(&self) -> &TextView {
        &self.text_view
    }

    pub fn set_content(&self, content: &str) {
        self.buffer.set_text(content);
    }

    pub fn get_content(&self) -> String {
        self.buffer.text(&self.buffer.start_iter(), &self.buffer.end_iter(), false).to_string()
    }

    pub fn set_cursor_position(&self, position: usize) {
        let iter = self.buffer.iter_at_offset(position as i32);
        self.buffer.place_cursor(&iter);
    }

    pub fn get_cursor_position(&self) -> usize {
        let iter = self.buffer.iter_at_mark(self.buffer.insert_mark());
        iter.offset() as usize
    }
}

impl Clone for WriterView {
    fn clone(&self) -> Self {
        Self {
            container: self.container.clone(),
            text_view: self.text_view.clone(),
            buffer: self.buffer.clone(),
            controller: self.controller.clone(),
            font_combo: self.font_combo.clone(),
            size_spin: self.size_spin.clone(),
            bold_btn: self.bold_btn.clone(),
            italic_btn: self.italic_btn.clone(),
            underline_btn: self.underline_btn.clone(),
            strikethrough_btn: self.strikethrough_btn.clone(),
            align_left_btn: self.align_left_btn.clone(),
            align_center_btn: self.align_center_btn.clone(),
            align_right_btn: self.align_right_btn.clone(),
            align_justify_btn: self.align_justify_btn.clone(),
            bullet_btn: self.bullet_btn.clone(),
            numbered_btn: self.numbered_btn.clone(),
            fg_color_btn: self.fg_color_btn.clone(),
            bg_color_btn: self.bg_color_btn.clone(),
        }
    }
}