//! macOS-inspired colors and small, consistently sized controls.
use eframe::egui::{self, Color32, FontId, RichText, Stroke, TextStyle};

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub sidebar: Color32,
    pub chrome: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub line: Color32,
    pub selection: Color32,
    pub hover: Color32,
    pub find_match: Color32,
    pub selected_match: Color32,
    pub accent: Color32,
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                canvas: Color32::from_rgb(28, 28, 30),
                sidebar: Color32::from_rgb(38, 38, 41),
                chrome: Color32::from_rgb(44, 44, 46),
                text: Color32::from_rgb(240, 240, 243),
                secondary: Color32::from_rgb(166, 166, 174),
                line: Color32::from_white_alpha(22),
                selection: Color32::from_rgb(61, 64, 72),
                find_match: Color32::from_rgb(112, 74, 8),
                selected_match: Color32::from_rgb(150, 91, 0),
                hover: Color32::from_white_alpha(12),
                accent: Color32::from_rgb(80, 158, 255),
            }
        } else {
            Self {
                canvas: Color32::WHITE,
                sidebar: Color32::from_rgb(242, 242, 245),
                chrome: Color32::from_rgb(247, 247, 249),
                text: Color32::from_rgb(29, 29, 31),
                secondary: Color32::from_rgb(105, 105, 113),
                line: Color32::from_black_alpha(22),
                selection: Color32::from_rgb(217, 226, 239),
                find_match: Color32::from_rgb(255, 220, 128),
                selected_match: Color32::from_rgb(255, 178, 35),
                hover: Color32::from_black_alpha(8),
                accent: Color32::from_rgb(0, 100, 210),
            }
        }
    }
    pub fn frame(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.chrome)
            .inner_margin(egui::Margin::symmetric(12, 6))
    }
}
pub fn apply(ctx: &egui::Context, appearance: Appearance) -> Palette {
    let dark = match appearance {
        Appearance::System => ctx.system_theme().unwrap_or(egui::Theme::Light) == egui::Theme::Dark,
        Appearance::Light => false,
        Appearance::Dark => true,
    };
    let palette = Palette::new(dark);
    let mut style = egui::Style::default();
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = palette.canvas;
    visuals.window_fill = palette.chrome;
    visuals.extreme_bg_color = palette.canvas;
    visuals.faint_bg_color = palette.sidebar;
    visuals.override_text_color = Some(palette.text);
    visuals.weak_text_color = Some(palette.secondary);
    visuals.selection.bg_fill = if dark {
        Color32::from_rgb(40, 81, 135)
    } else {
        Color32::from_rgb(192, 219, 254)
    };
    visuals.selection.stroke = Stroke::new(1.0, palette.text);
    visuals.hyperlink_color = palette.accent;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(0.5, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
    visuals.widgets.inactive.weak_bg_fill = palette.chrome;
    visuals.widgets.inactive.bg_stroke = Stroke::new(0.5, palette.line);
    visuals.widgets.hovered.weak_bg_fill = palette.selection;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.weak_bg_fill = palette.selection;
    visuals.text_cursor.stroke = Stroke::new(1.5, palette.accent);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.corner_radius = egui::CornerRadius::same(5);
    }
    style.visuals = visuals;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.animation_time = 0.15;
    ctx.set_style(style);
    palette
}

pub fn install_fonts(ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    {
        let mut fonts = egui::FontDefinitions::default();
        for (name, path, family) in [
            (
                "macos-ui",
                "/System/Library/Fonts/SFNS.ttf",
                egui::FontFamily::Proportional,
            ),
            (
                "macos-editor",
                "/System/Library/Fonts/Menlo.ttc",
                egui::FontFamily::Monospace,
            ),
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(name.into(), egui::FontData::from_owned(bytes).into());
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, name.into());
            }
        }
        ctx.set_fonts(fonts);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = ctx;
}

#[derive(Clone, Copy)]
pub enum Icon {
    Sidebar,
    Search,
    File,
    Folder,
    Up,
    Plus,
    Close,
}
pub fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.2, color);
    let center = rect.center();
    let rect = egui::Rect::from_center_size(center, egui::vec2(15.0, 15.0));
    match icon {
        Icon::Sidebar => {
            painter.rect_stroke(
                rect.shrink2(egui::vec2(0.0, 1.5)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    rect.left_top() + egui::vec2(5.0, 2.0),
                    rect.left_bottom() + egui::vec2(5.0, -2.0),
                ],
                stroke,
            );
        }
        Icon::Search => {
            let c = center - egui::vec2(2.0, 2.0);
            painter.circle_stroke(c, 4.5, stroke);
            painter.line_segment(
                [c + egui::vec2(3.3, 3.3), center + egui::vec2(6.0, 6.0)],
                stroke,
            );
        }
        Icon::File => {
            painter.rect_stroke(
                rect.shrink2(egui::vec2(2.0, 0.0)),
                1,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [-2.0, 2.0, 5.0] {
                painter.line_segment(
                    [center + egui::vec2(-2.5, y), center + egui::vec2(2.5, y)],
                    stroke,
                );
            }
        }
        Icon::Folder => {
            let at = |x, y| rect.left_top() + egui::vec2(x, y);
            painter.add(egui::Shape::closed_line(
                vec![
                    at(1.0, 2.5),
                    at(5.5, 2.5),
                    at(7.0, 4.5),
                    at(14.0, 4.5),
                    at(14.0, 12.5),
                    at(1.0, 12.5),
                ],
                stroke,
            ));
        }
        Icon::Up => {
            painter.line_segment(
                [center + egui::vec2(0.0, 5.0), center - egui::vec2(0.0, 5.0)],
                stroke,
            );
            for x in [-4.0, 4.0] {
                painter.line_segment(
                    [center - egui::vec2(0.0, 5.0), center + egui::vec2(x, -1.0)],
                    stroke,
                );
            }
        }
        Icon::Plus => {
            painter.line_segment(
                [center - egui::vec2(5.0, 0.0), center + egui::vec2(5.0, 0.0)],
                stroke,
            );
            painter.line_segment(
                [center - egui::vec2(0.0, 5.0), center + egui::vec2(0.0, 5.0)],
                stroke,
            );
        }
        Icon::Close => {
            painter.line_segment(
                [center - egui::vec2(3.5, 3.5), center + egui::vec2(3.5, 3.5)],
                stroke,
            );
            painter.line_segment(
                [
                    center - egui::vec2(3.5, -3.5),
                    center + egui::vec2(3.5, -3.5),
                ],
                stroke,
            );
        }
    }
}
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 5, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    paint_icon(ui.painter(), rect, icon, ui.visuals().text_color());
    response.on_hover_text(label)
}

/// A light dotted line where soft wrap breaks the text.
pub fn wrap_guide(painter: &egui::Painter, x: f32, palette: Palette) {
    let clip = painter.clip_rect();
    painter.extend(egui::Shape::dashed_line(
        &[egui::pos2(x, clip.top()), egui::pos2(x, clip.bottom())],
        Stroke::new(1.0_f32, palette.secondary.gamma_multiply(0.5)),
        2.0,
        4.0,
    ));
}

fn line_number_font(font_size: f32) -> FontId {
    FontId::monospace(font_size * 0.8)
}

/// Room for the document's largest line number, at least two digits wide.
pub fn gutter_width(ui: &egui::Ui, lines: usize, font_size: f32) -> f32 {
    let digit = ui.fonts_mut(|f| f.glyph_width(&line_number_font(font_size), '0'));
    digit * lines.to_string().len().max(2) as f32 + 12.0
}

/// Numbers each source line beside its first row; wrapped rows get no number.
/// `painter` is clipped to the gutter, which sits outside the scrolling text.
pub fn line_numbers(
    painter: &egui::Painter,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    font_size: f32,
    palette: Palette,
) {
    let gutter = painter.clip_rect();
    let mut line = 1;
    let mut starts_line = true;
    for row in &galley.rows {
        let rect = row.rect().translate(galley_pos.to_vec2());
        if rect.top() > gutter.bottom() {
            break;
        }
        if starts_line && rect.bottom() >= gutter.top() {
            painter.text(
                egui::pos2(gutter.right() - 8.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                line,
                line_number_font(font_size),
                palette.secondary,
            );
        }
        starts_line = row.ends_with_newline;
        line += usize::from(row.ends_with_newline);
    }
}

/// The draggable line between the Split panes.
pub fn split_handle(ui: &mut egui::Ui, palette: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(8.0, ui.available_height()),
        egui::Sense::click_and_drag(),
    );
    let active = response.hovered() || response.dragged();
    let stroke = if active {
        Stroke::new(2.0_f32, palette.accent)
    } else {
        Stroke::new(1.0_f32, palette.line)
    };
    ui.painter().vline(rect.center().x, rect.y_range(), stroke);
    response.on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal)
}

/// A small disclosure arrow, pointing down when open.
fn paint_arrow(painter: &egui::Painter, center: egui::Pos2, open: bool, color: Color32) {
    let points = if open {
        [(-3.5, -2.0), (3.5, -2.0), (0.0, 2.5)]
    } else {
        [(-2.0, -3.5), (2.5, 0.0), (-2.0, 3.5)]
    };
    painter.add(egui::Shape::convex_polygon(
        points.map(|(x, y)| center + egui::vec2(x, y)).to_vec(),
        color,
        Stroke::NONE,
    ));
}

fn paint_label(ui: &egui::Ui, text: RichText, left: egui::Pos2, width: f32, color: Color32) -> f32 {
    let galley = egui::WidgetText::from(text.size(13.0)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width.max(1.0),
        FontId::proportional(13.0),
    );
    let size = galley.size();
    ui.painter().galley_with_override_text_color(
        left - egui::vec2(0.0, size.y * 0.5),
        galley,
        color,
    );
    size.x
}

/// The arrow that shows or hides a section, lined up with the arrows below it.
pub fn disclosure(ui: &mut egui::Ui, open: bool, palette: Palette) -> egui::Response {
    let label = if open { "Hide folder" } else { "Show folder" };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(16.0, 28.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::CollapsingHeader, ui.is_enabled(), label)
    });
    let color = if response.hovered() {
        palette.text
    } else {
        palette.secondary
    };
    let center = egui::pos2(rect.left() + 9.0, rect.center().y);
    paint_arrow(ui.painter(), center, open, color);
    response.on_hover_text(label)
}

/// The folder view's title, which opens a menu.
pub fn folder_title(ui: &mut egui::Ui, name: &str, width: f32, palette: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name));
    if response.hovered() {
        ui.painter().rect_filled(rect, 5, palette.hover);
    }
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 9.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    paint_icon(ui.painter(), icon, Icon::Folder, palette.secondary);
    let left = egui::pos2(rect.left() + 23.0, rect.center().y);
    let used = paint_label(
        ui,
        RichText::new(name).strong(),
        left,
        rect.width() - 43.0,
        palette.text,
    );
    paint_arrow(
        ui.painter(),
        left + egui::vec2(used + 10.0, 0.0),
        true,
        palette.secondary,
    );
    response
}

/// A row in the folder view. `folder` is whether a folder is expanded.
#[allow(clippy::too_many_arguments)]
pub fn tree_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    name: &str,
    depth: usize,
    height: f32,
    folder: Option<bool>,
    selected: bool,
    usable: bool,
    palette: Palette,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let response = ui.interact(rect, id, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::SelectableLabel, ui.is_enabled(), name)
    });
    if selected {
        ui.painter().rect_filled(rect, 5, palette.selection);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 5, palette.hover);
    }
    let fade = |color: Color32| {
        if usable {
            color
        } else {
            color.gamma_multiply(0.5)
        }
    };
    let left = rect.left() + depth as f32 * 14.0;
    let y = rect.center().y;
    if let Some(open) = folder {
        paint_arrow(
            ui.painter(),
            egui::pos2(left + 9.0, y),
            open,
            palette.secondary,
        );
    }
    let icon = egui::Rect::from_center_size(egui::pos2(left + 25.0, y), egui::vec2(16.0, 16.0));
    let kind = if folder.is_some() {
        Icon::Folder
    } else {
        Icon::File
    };
    paint_icon(ui.painter(), icon, kind, fade(palette.secondary));
    let left = egui::pos2(left + 39.0, y);
    paint_label(
        ui,
        RichText::new(name),
        left,
        rect.right() - left.x - 6.0,
        fade(palette.text),
    );
    response
}

/// A message in place of a folder's contents.
pub fn tree_note(ui: &mut egui::Ui, text: &str, depth: usize, height: f32, palette: Palette) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let left = egui::pos2(rect.left() + depth as f32 * 14.0 + 17.0, rect.center().y);
    paint_label(
        ui,
        RichText::new(text),
        left,
        rect.right() - left.x - 6.0,
        palette.secondary,
    );
}

/// A full-width, left-aligned file row, independent of font glyph coverage.
pub fn file_row(
    ui: &mut egui::Ui,
    name: &str,
    path: &str,
    selected: bool,
    dirty: bool,
    close_label: Option<&str>,
    palette: Palette,
) -> (egui::Response, bool) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::SelectableLabel, ui.is_enabled(), name)
    });
    let fill = if selected {
        palette.selection
    } else if response.hovered() {
        palette.hover
    } else {
        Color32::TRANSPARENT
    };
    let alpha =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.15);
    ui.painter().rect_filled(rect, 5, fill);
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    paint_icon(ui.painter(), icon_rect, Icon::File, palette.secondary);
    let text = egui::WidgetText::from(RichText::new(name).size(13.0));
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.width() - 65.0).max(1.0),
        FontId::proportional(13.0),
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 32.0, rect.center().y - galley.size().y * 0.5),
        galley,
        palette.text,
    );
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 14.0, rect.center().y),
        egui::vec2(22.0, 22.0),
    );
    let mut close = false;
    if let Some(label) = close_label {
        let close_response =
            ui.interact(close_rect, response.id.with("close"), egui::Sense::click());
        close_response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                ui.is_enabled(),
                format!("{label}: {name}"),
            )
        });
        close = close_response.clicked();
        if close_response.hovered() || close_response.has_focus() {
            ui.painter().rect_filled(close_rect, 4, palette.hover);
        }
        if response.hovered() || close_response.has_focus() || alpha > 0.0 {
            paint_icon(
                ui.painter(),
                close_rect,
                Icon::Close,
                palette.secondary.gamma_multiply(alpha.max(0.5)),
            );
        } else if dirty {
            ui.painter()
                .circle_filled(close_rect.center(), 3.0, palette.secondary);
        }
        close_response.on_hover_text(if dirty {
            format!("Unsaved changes · {label}")
        } else {
            label.to_owned()
        });
    }
    (response.on_hover_text(path), close)
}

/// Lays out the editor text, highlighting `matches`. Without `wrap`, lines keep
/// their full length; egui would otherwise wrap them to the visible width.
pub fn editor_layout(
    matches: &[std::ops::Range<usize>],
    wrap: bool,
    font_size: f32,
    palette: Palette,
) -> impl FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley> {
    // TextEdit lays out again after editing. Only the initial text is
    // guaranteed to match the cached UTF-8 byte offsets.
    let mut ranges = Some(matches);
    move |ui, text, width| {
        let mut job = egui::text::LayoutJob::simple(
            text.as_str().to_owned(),
            FontId::monospace(font_size),
            palette.text,
            if wrap { width } else { f32::INFINITY },
        );
        if let Some(matches) = ranges.take().filter(|m| !m.is_empty()) {
            highlight_matches(&mut job, matches, palette.find_match);
        }
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }
}

fn highlight_matches(
    job: &mut egui::text::LayoutJob,
    matches: &[std::ops::Range<usize>],
    amber: Color32,
) {
    let plain = job.sections.remove(0);
    let mut start = 0;
    for range in matches {
        if start < range.start {
            job.sections.push(egui::text::LayoutSection {
                byte_range: start..range.start,
                ..plain.clone()
            });
        }
        let mut section = plain.clone();
        section.byte_range = range.clone();
        section.format.background = amber;
        job.sections.push(section);
        start = range.end;
    }
    if start < job.text.len() {
        job.sections.push(egui::text::LayoutSection {
            byte_range: start..job.text.len(),
            ..plain
        });
    }
}
