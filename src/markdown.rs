//! Native CommonMark preview powered by egui_commonmark.
use eframe::egui::{self, FontId, TextStyle};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

pub type Cache = CommonMarkCache;

/// The widest a line of prose gets, so it stays readable in a large window.
pub fn reading_width(size: f32) -> f32 {
    size * 42.0
}

pub fn render(ui: &mut egui::Ui, cache: &mut Cache, source: &str, size: f32) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(reading_width(size)));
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
        });
}
