//! Native CommonMark preview powered by egui_commonmark.
use eframe::egui::{self, FontId, TextStyle};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

pub type Cache = CommonMarkCache;

/// The widest a line of prose gets, so it stays readable in a large window.
pub fn reading_width(size: f32) -> f32 {
    size * 42.0
}

/// Cheatsheet entries: a name and an example the preview can display.
pub const EXAMPLES: &[(&str, &str)] = &[
    ("Headings", "# Title\n## Section\n### Subsection"),
    ("Bold", "**bold**"),
    ("Italic", "*italic*"),
    ("Strikethrough", "~~struck out~~"),
    ("Link", "[link text](https://example.com)"),
    ("Bulleted list", "- First\n- Second\n  - Nested"),
    ("Numbered list", "1. First\n2. Second"),
    ("Task list", "- [ ] To do\n- [x] Done"),
    ("Quote", "> Quoted text"),
    ("Inline code", "`inline code`"),
    ("Code block", "```rust\nlet answer = 42;\n```"),
    (
        "Table",
        "| Name | Count |\n| --- | --- |\n| Apples | 3 |\n| Pears | 5 |",
    ),
    ("Footnote", "A claim.[^1]\n\n[^1]: The source."),
    ("Horizontal rule", "Above\n\n---\n\nBelow"),
];

/// Shows each example beside its rendering. Returns the entry that was clicked.
pub fn cheatsheet(ui: &mut egui::Ui, cache: &mut Cache) -> Option<(&'static str, &'static str)> {
    const SOURCE_WIDTH: f32 = 290.0;
    let mut clicked = None;
    for &(name, source) in EXAMPLES {
        // Tables and code blocks need distinct ids for each example.
        ui.push_id(name, |ui| {
            ui.separator();
            ui.label(egui::RichText::new(name).small().weak());
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(SOURCE_WIDTH, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(SOURCE_WIDTH);
                        let text = egui::RichText::new(source).font(FontId::monospace(13.0));
                        if ui
                            .add(egui::Button::new(text).wrap())
                            .on_hover_text("Click to copy")
                            .clicked()
                        {
                            clicked = Some((name, source));
                        }
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| content(ui, cache, source, 14.0),
                );
            });
        });
    }
    clicked
}

pub fn render(ui: &mut egui::Ui, cache: &mut Cache, source: &str, size: f32) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(reading_width(size)));
            content(ui, cache, source, size);
        });
}

fn content(ui: &mut egui::Ui, cache: &mut Cache, source: &str, size: f32) {
    // Keep typography local to the preview; editor zoom also scales the document.
    let style = ui.style_mut();
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(size));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(size * 1.9));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(size * 0.9));
    style.spacing.item_spacing.y = size * 0.5;
    style.url_in_tooltip = true;
    CommonMarkViewer::new().show(ui, cache, source);
}
