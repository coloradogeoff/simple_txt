mod browser;
mod design;
#[cfg(target_os = "macos")]
mod finder;
mod links;
mod markdown;
use design::{Appearance, Icon, Palette};
use eframe::egui::{
    self, Color32, FontId, Id, Key, KeyboardShortcut, Modifiers, RichText, TextEdit, Vec2,
    text::{CCursor, CCursorRange},
};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};
use txt::FileState;

const EDITOR: &str = "document";
#[derive(Clone)]
enum Action {
    New,
    Open(Option<PathBuf>),
    Close,
    Quit,
}
/// Which panes a document shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Editor,
    Split,
    Preview,
}
impl View {
    fn next(self) -> Self {
        match self {
            Self::Editor => Self::Split,
            Self::Split => Self::Preview,
            Self::Preview => Self::Editor,
        }
    }
}
struct Document {
    view: View,
    id: u64,
    text: String,
    file: Option<FileState>,
    dirty: bool,
    read_only: bool,
    pending_selection: Option<std::ops::Range<usize>>,
    selection: std::ops::Range<usize>,
    words: usize,
    lines: usize,
}
impl Document {
    fn blank(id: u64, read_only: bool) -> Self {
        Self {
            id,
            view: View::Editor,
            text: String::new(),
            file: None,
            dirty: false,
            read_only,
            pending_selection: Some(0..0),
            selection: 0..0,
            words: 0,
            lines: 1,
        }
    }
    fn name(&self) -> String {
        self.file
            .as_ref()
            .and_then(|f| f.path.file_name())
            .map_or_else(
                || format!("Untitled {}", self.id),
                |name| name.to_string_lossy().into_owned(),
            )
    }
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct RecentFiles {
    paths: Vec<PathBuf>,
}
impl RecentFiles {
    fn record(&mut self, path: PathBuf) {
        self.paths.retain(|p| p != &path);
        self.paths.insert(0, path);
        self.paths.truncate(10);
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct DisplayPreferences {
    check_spelling: bool,
    line_numbers: bool,
    /// The editor's share of the width in Split.
    split: f32,
    appearance: Appearance,
    sidebar_visible: bool,
    wrap: bool,
    columns: usize,
    font_size: f32,
}
impl Default for DisplayPreferences {
    fn default() -> Self {
        Self {
            check_spelling: true,
            line_numbers: true,
            split: 0.5,
            appearance: Appearance::System,
            sidebar_visible: true,
            wrap: true,
            columns: 72,
            font_size: 16.0,
        }
    }
}
struct RenameDialog {
    name: String,
    select_stem: bool,
    error: Option<String>,
}

struct App {
    rename: Option<RenameDialog>,
    check_spelling: bool,
    line_numbers: bool,
    /// The editor's share of the width in Split.
    split: f32,
    #[cfg(target_os = "macos")]
    spelling: finder::Spelling,
    document: Document,
    other_documents: Vec<Document>,
    next_id: u64,
    open_read_only: bool,
    recent: RecentFiles,
    browser: browser::Browser,
    closing: bool,
    quit_discarded: std::collections::HashSet<u64>,
    wrap: bool,
    columns: usize,
    font_size: f32,
    force_preview: bool,
    appearance: Appearance,
    last_appearance: Option<Appearance>,
    sidebar_visible: bool,
    text_options_open: bool,
    show_replace: bool,
    find_open: bool,
    query: String,
    replacement: String,
    links: Vec<links::Link>,
    matches: Vec<std::ops::Range<usize>>,
    match_index: usize,
    search_dirty: bool,
    case_sensitive: bool,
    pending: Option<Action>,
    error: Option<String>,
    message: String,
    help: bool,
    cheatsheet: bool,
    cheatsheet_copied: Option<&'static str>,
    cheatsheet_cache: markdown::Cache,
    goto_open: bool,
    goto: String,
    focus: bool,
    preview_cache: markdown::Cache,
    title_dirty: bool,
}
impl App {
    fn new(path: Option<PathBuf>, columns: usize, read_only: bool, preview: bool) -> Self {
        let mut app = Self {
            #[cfg(target_os = "macos")]
            spelling: Default::default(),
            document: Document {
                view: if preview { View::Split } else { View::Editor },
                ..Document::blank(1, read_only)
            },
            other_documents: vec![],
            next_id: 2,
            open_read_only: read_only,
            recent: RecentFiles::default(),
            browser: Default::default(),
            closing: false,
            quit_discarded: Default::default(),
            wrap: true,
            columns,
            font_size: 16.0,
            force_preview: preview,
            check_spelling: true,
            line_numbers: true,
            split: 0.5,
            appearance: Appearance::System,
            sidebar_visible: true,
            last_appearance: None,
            text_options_open: false,
            show_replace: false,
            find_open: false,
            query: String::new(),
            replacement: String::new(),
            links: vec![],
            matches: vec![],
            match_index: 0,
            search_dirty: false,
            case_sensitive: false,
            rename: None,
            pending: None,
            error: None,
            message: "Ready".into(),
            help: false,
            cheatsheet: false,
            cheatsheet_copied: None,
            cheatsheet_cache: markdown::Cache::default(),
            goto_open: false,
            goto: String::new(),
            focus: true,
            preview_cache: markdown::Cache::default(),
            title_dirty: true,
        };
        if let Some(path) = path {
            app.load(path);
        }
        app
    }
    fn restore_recent(&mut self, storage: Option<&dyn eframe::Storage>) {
        if let Some(storage) = storage {
            let prefs: DisplayPreferences =
                eframe::get_value(storage, "display-preferences").unwrap_or_default();
            self.check_spelling = prefs.check_spelling;
            self.line_numbers = prefs.line_numbers;
            self.split = if prefs.split.is_finite() {
                prefs.split.clamp(0.0, 1.0)
            } else {
                0.5
            };
            self.appearance = prefs.appearance;
            self.sidebar_visible = prefs.sidebar_visible;
            self.wrap = prefs.wrap;
            self.columns = prefs.columns.clamp(20, 240);
            self.font_size = if prefs.font_size.is_finite() {
                prefs.font_size.clamp(10.0, 32.0)
            } else {
                16.0
            };
            let saved: RecentFiles = eframe::get_value(storage, "recent-files").unwrap_or_default();
            for path in saved.paths.into_iter().rev() {
                self.recent.record(path);
            }
        }
    }
    fn actions_enabled(&self) -> bool {
        self.pending.is_none() && self.error.is_none() && self.rename.is_none()
    }

    fn rename_current(&mut self, name: &str) -> std::io::Result<()> {
        let file = self.document.file.as_mut().unwrap();
        let old = file.path.clone();
        if self.other_documents.iter().any(|d| {
            d.file
                .as_ref()
                .is_some_and(|f| f.path == old.with_file_name(name))
        }) {
            return Err(std::io::Error::other(
                "Another open document has that name in this folder.",
            ));
        }
        file.rename(name)?;
        self.recent.paths.retain(|p| p != &old);
        self.recent.record(file.path.clone());
        self.title_dirty = true;
        self.message = "Renamed".into();
        self.browser.refresh();
        Ok(())
    }

    /// Copies the current document, with any unsaved edits, to a new file and opens it.
    fn duplicate_current(&mut self) {
        let Some(file) = &self.document.file else {
            return;
        };
        let taken = |path: &Path| {
            self.other_documents
                .iter()
                .any(|d| d.file.as_ref().is_some_and(|f| f.path == path))
        };
        match file.duplicate(&self.document.text, taken) {
            Ok(copy) => {
                self.recent.record(copy.path.clone());
                let mut document = Document::blank(self.next_id, false);
                self.next_id += 1;
                document.view = self.document.view;
                document.text = self.document.text.clone();
                document.file = Some(copy);
                self.activate(document);
                self.message = "Duplicated".into();
                self.browser.refresh();
            }
            Err(e) => self.error = Some(format!("Could not duplicate the file: {e}")),
        }
    }

    fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.rename.take() else {
            return;
        };
        let mut submit = false;
        let modal = egui::Modal::new(Id::new("rename")).show(ctx, |ui| {
            ui.heading("Rename file");
            let mut field = TextEdit::singleline(&mut dialog.name)
                .desired_width(320.0)
                .show(ui);
            if dialog.select_stem {
                field.response.request_focus();
                let end = std::path::Path::new(&dialog.name)
                    .file_stem()
                    .unwrap_or_default()
                    .len();
                field.state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(dialog.name[..end].chars().count()),
                )));
                field.state.store(ctx, field.response.id);
                dialog.select_stem = false;
            }
            if let Some(error) = &dialog.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                submit = ui.button("Rename").clicked() || ui.input(|i| i.key_pressed(Key::Enter));
            });
        });
        if !modal.should_close() {
            if !submit {
                self.rename = Some(dialog);
                return;
            }
            if let Err(e) = self.rename_current(&dialog.name) {
                dialog.error = Some(e.to_string());
                dialog.select_stem = true;
                self.rename = Some(dialog);
                return;
            }
        }
        self.focus = true;
        ctx.request_repaint();
    }

    fn sidebar(&mut self, ctx: &egui::Context, palette: Palette) {
        if !self.sidebar_visible {
            return;
        }
        let mut selected = None;
        let mut close = None;
        let mut rename = None;
        let mut duplicate = None;
        let mut browse = None;
        let mut recent_path = None;
        let mut forget = None;
        let mut clear_recent = false;
        let enabled = self.actions_enabled();
        egui::SidePanel::left("files-sidebar")
            .default_width(224.0)
            .min_width(172.0)
            .max_width(480.0)
            .show_separator_line(false)
            .resizable(true)
            .frame(
                egui::Frame::new()
                    .fill(palette.sidebar)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let recent_height = ui.available_height() * 0.35;
                    if !self.recent.paths.is_empty() {
                        egui::TopBottomPanel::bottom("recent-files")
                            .frame(egui::Frame::new().inner_margin(egui::Margin {
                                top: 6,
                                ..Default::default()
                            }))
                            .resizable(false)
                            .show_inside(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("recent-list")
                                    .max_height(recent_height)
                                    // Grow to fit instead of keeping the collapsed height.
                                    .min_scrolled_height(recent_height)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        egui::CollapsingHeader::new(
                                            RichText::new("RECENT FILES")
                                                .small()
                                                .color(palette.secondary),
                                        )
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            for path in &self.recent.paths {
                                                let name = path
                                                    .file_name()
                                                    .unwrap_or(path.as_os_str())
                                                    .to_string_lossy();
                                                ui.push_id(path, |ui| {
                                                    let (response, removed) = design::file_row(
                                                        ui,
                                                        &name,
                                                        &path.display().to_string(),
                                                        false,
                                                        false,
                                                        Some("Remove from Recent Files"),
                                                        palette,
                                                    );
                                                    let mut remove = removed;
                                                    response.context_menu(|ui| {
                                                        if ui
                                                            .button("Remove from Recent Files")
                                                            .clicked()
                                                        {
                                                            remove = true;
                                                            ui.close();
                                                        }
                                                        if ui.button("Clear Recent Files").clicked()
                                                        {
                                                            clear_recent = true;
                                                            ui.close();
                                                        }
                                                    });
                                                    if remove {
                                                        forget = Some(path.clone());
                                                    } else if response.clicked() {
                                                        recent_path = Some(path.clone());
                                                    }
                                                });
                                            }
                                        });
                                    });
                            });
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new("OPEN FILES").small().color(palette.secondary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if design::icon_button(ui, Icon::Plus, "New document · ⌘N").clicked()
                            {
                                self.request(Action::New, ctx);
                            }
                        });
                    });
                    let open_height = if self.browser.active && self.browser.collapsed {
                        // Leave room for the folder view's title.
                        (ui.available_height() - 48.0).max(0.0)
                    } else if self.browser.active {
                        ui.available_height() * 0.4
                    } else {
                        f32::INFINITY
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("files-list")
                        .max_height(open_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let mut documents: Vec<_> = std::iter::once(&self.document)
                                .chain(&self.other_documents)
                                .collect();
                            documents.sort_by_key(|d| d.id);
                            for document in documents {
                                let path = document.file.as_ref().map_or_else(
                                    || "Unsaved document".into(),
                                    |f| f.path.display().to_string(),
                                );
                                ui.push_id(document.id, |ui| {
                                    let (response, closed) = design::file_row(
                                        ui,
                                        &document.name(),
                                        &path,
                                        document.id == self.document.id,
                                        document.dirty,
                                        Some("Close file"),
                                        palette,
                                    );
                                    if document.file.is_some() && !document.read_only {
                                        response.context_menu(|ui| {
                                            if ui.button("Rename…").clicked() {
                                                rename = Some(document.id);
                                                ui.close();
                                            }
                                            if ui.button("Duplicate").clicked() {
                                                duplicate = Some(document.id);
                                                ui.close();
                                            }
                                        });
                                        if response.double_clicked() {
                                            rename = Some(document.id);
                                        }
                                    }
                                    if closed {
                                        close = Some(document.id);
                                    } else if response.clicked() {
                                        selected = Some(document.id);
                                    }
                                });
                            }
                        });
                    if self.browser.active {
                        ui.separator();
                        let file = self.document.file.as_ref().map(|f| f.path.as_path());
                        browse = self.browser.show(ui, palette, file);
                    }
                });
            });
        if let Some(id) = selected {
            self.switch_document(id);
        }
        if let Some(id) = rename {
            self.switch_document(id);
            self.focus = false;
            self.rename = Some(RenameDialog {
                name: self.document.name(),
                select_stem: true,
                error: None,
            });
        }
        match browse {
            Some(browser::Action::Open(path)) if path.is_file() => self.load(path),
            Some(browser::Action::Open(path)) => {
                self.error = Some(format!("File is no longer available: {}", path.display()));
                self.browser.refresh();
            }
            Some(browser::Action::CopyPath(path)) => {
                ctx.copy_text(path.display().to_string());
                self.message = "Path copied".into();
            }
            #[cfg(target_os = "macos")]
            Some(browser::Action::Reveal(path)) => self.reveal(&path),
            None => {}
        }
        if let Some(id) = duplicate {
            self.switch_document(id);
            self.duplicate_current();
        }
        if let Some(id) = close {
            self.switch_document(id);
            self.request(Action::Close, ctx);
        }
        if let Some(path) = forget {
            self.recent.paths.retain(|p| p != &path);
        }
        if clear_recent {
            self.recent.paths.clear();
        }
        if let Some(path) = recent_path {
            self.open_recent(path);
        }
    }
    /// The current file's path: click to copy, right-click for more.
    fn status_path(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.document.file.as_ref().map(|f| f.path.clone()) else {
            return;
        };
        let full = path.display().to_string();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let font = egui::TextStyle::Small.resolve(ui.style());
        let width = ui.available_width() - 12.0;
        let Some(text) = elide_start(&display_path(&path, home.as_deref()), |text| {
            let galley =
                ui.painter()
                    .layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER);
            galley.size().x <= width
        }) else {
            return;
        };
        let response = ui
            .add(
                egui::Label::new(RichText::new(text).color(ui.visuals().text_color()))
                    .extend()
                    .selectable(false)
                    .sense(egui::Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{full}\nClick to copy"));
        let mut copy = response.clicked();
        response.context_menu(|ui| {
            // The status bar's small, muted text style is not meant for menus.
            ui.style_mut().override_text_style = None;
            ui.visuals_mut().override_text_color = None;
            if ui.button("Copy Path").clicked() {
                copy = true;
                ui.close();
            }
            #[cfg(target_os = "macos")]
            if ui
                .add_enabled(path.exists(), egui::Button::new("Reveal in Finder"))
                .clicked()
            {
                self.reveal(&path);
                ui.close();
            }
        });
        if copy {
            ui.ctx().copy_text(full);
            self.message = "Path copied".into();
        }
    }
    #[cfg(target_os = "macos")]
    fn reveal(&mut self, path: &Path) {
        let revealed = std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .status();
        if !revealed.is_ok_and(|s| s.success()) {
            self.error = Some(format!("Could not reveal {} in Finder.", path.display()));
        }
    }
    fn text_options(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(250.0);
        ui.label(RichText::new("Text & Appearance").strong());
        ui.add_space(8.0);
        #[cfg(target_os = "macos")]
        if ui
            .checkbox(&mut self.check_spelling, "Check spelling while typing")
            .changed()
        {
            self.spelling.reset();
        }
        ui.checkbox(&mut self.line_numbers, "Show line numbers");
        ui.checkbox(&mut self.wrap, "Soft wrap");
        ui.add_enabled(
            self.wrap,
            egui::Slider::new(&mut self.columns, 20..=240).text("columns"),
        );
        ui.add(egui::Slider::new(&mut self.font_size, 10.0..=32.0).text("Text size"));
        if ui.small_button("Reset text settings").clicked() {
            self.wrap = true;
            self.columns = 72;
            self.font_size = 16.0;
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Appearance").small().weak());
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.appearance, Appearance::System, "System");
            ui.selectable_value(&mut self.appearance, Appearance::Light, "Light");
            ui.selectable_value(&mut self.appearance, Appearance::Dark, "Dark");
        });
        #[cfg(target_os = "macos")]
        {
            ui.separator();
            ui.label(
                RichText::new("Make txt the default editor for")
                    .small()
                    .weak(),
            );
            ui.horizontal(|ui| {
                for (label, markdown) in [("Plain text (.txt)", false), ("Markdown (.md)", true)] {
                    if ui.button(label).clicked() {
                        finder::set_default(markdown);
                    }
                }
            });
        }
    }
    fn set_view(&mut self, view: View) {
        if self.document.view == View::Preview && view != View::Preview && !self.find_open {
            self.focus = true;
        }
        self.document.view = view;
    }
    /// Brings the source text back before an action that works on it.
    fn reveal_source(&mut self) {
        if self.document.view == View::Preview {
            self.document.view = View::Split;
        }
    }
    fn focus_find(&mut self, ctx: &egui::Context) {
        self.reveal_source();
        self.find_open = true;
        self.focus = false;
        ctx.memory_mut(|m| m.request_focus(Id::new("find")));
    }
    fn cycle_document(&mut self, previous: bool) {
        let mut ids: Vec<_> = std::iter::once(&self.document)
            .chain(&self.other_documents)
            .map(|d| d.id)
            .collect();
        ids.sort_unstable();
        let at = ids
            .iter()
            .position(|id| *id == self.document.id)
            .unwrap_or(0);
        let next = if previous {
            (at + ids.len() - 1) % ids.len()
        } else {
            (at + 1) % ids.len()
        };
        self.switch_document(ids[next]);
    }
    fn open_recent(&mut self, path: PathBuf) {
        if path.is_file() {
            self.load(path);
        } else {
            self.error = Some(format!(
                "Recent file is no longer available: {}",
                path.display()
            ));
        }
    }
    fn editor_id(&self) -> Id {
        Id::new((EDITOR, self.document.id))
    }
    fn switch_document(&mut self, id: u64) {
        if let Some(index) = self.other_documents.iter().position(|d| d.id == id) {
            std::mem::swap(&mut self.document, &mut self.other_documents[index]);
            self.focus = true;
            self.title_dirty = true;
            self.refresh();
            self.matches.clear();
            self.preview_cache = markdown::Cache::default();
        }
    }
    fn activate(&mut self, document: Document) {
        let previous = std::mem::replace(&mut self.document, document);
        if previous.file.is_some() || !previous.text.is_empty() || previous.dirty {
            self.other_documents.push(previous);
        }
        self.focus = true;
        self.title_dirty = true;
        self.refresh();
        self.matches.clear();
        self.preview_cache = markdown::Cache::default();
    }
    fn load(&mut self, path: PathBuf) {
        let path = std::fs::canonicalize(&path).unwrap_or_else(|_| {
            if path.is_absolute() {
                path.clone()
            } else {
                std::env::current_dir().unwrap_or_default().join(&path)
            }
        });
        if let Some(id) = std::iter::once(&self.document)
            .chain(&self.other_documents)
            .find(|d| d.file.as_ref().is_some_and(|f| f.path == path))
            .map(|d| d.id)
        {
            self.switch_document(id);
            self.recent.record(path);
            return;
        }
        match FileState::load(&path) {
            Ok((file, text)) => {
                let mut document = Document::blank(self.next_id, self.open_read_only);
                self.next_id += 1;
                if self.force_preview || is_markdown(&path) {
                    document.view = View::Split;
                }
                document.text = text;
                document.file = Some(file);
                self.activate(document);
                self.recent.record(path);
                self.message = "Opened".into();
            }
            Err(e) => self.error = Some(format!("Could not open {}: {e}", path.display())),
        }
    }
    fn reset_editor(&mut self) {
        self.document.pending_selection = Some(0..0);
        self.document.selection = 0..0;
        self.focus = true;
        self.title_dirty = true;
    }
    fn refresh(&mut self) {
        #[cfg(target_os = "macos")]
        self.spelling.reset();
        self.document.words = self.document.text.split_whitespace().count();
        self.document.lines = self.document.text.bytes().filter(|b| *b == b'\n').count() + 1;
        self.links = links::find(&self.document.text);
        self.search_dirty = true;
    }
    /// Marks misspellings, except in web addresses and in Markdown code.
    #[cfg(target_os = "macos")]
    fn receive_spelling(&mut self, revision: u64, pairs: Vec<[usize; 2]>) {
        self.spelling.receive(&self.document.text, revision, pairs);
        let links: Vec<_> = self.links.iter().map(|l| l.chars.clone()).collect();
        self.spelling.skip(&links);
        let file = self.document.file.as_ref();
        if file.is_some_and(|f| is_markdown(&f.path)) {
            self.spelling
                .skip(&markdown::code_ranges(&self.document.text));
        }
    }
    fn changed(&mut self) {
        self.document.dirty = self
            .document
            .file
            .as_ref()
            .map_or(!self.document.text.is_empty(), |f| {
                f.dirty(&self.document.text)
            });
        self.title_dirty = true;
        self.refresh();
    }
    fn save(&mut self, save_as: bool) -> bool {
        if self.document.read_only {
            self.error = Some("This document is read only.".into());
            return false;
        }
        if save_as || self.document.file.is_none() {
            let name = self
                .document
                .file
                .as_ref()
                .and_then(|f| f.path.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled.txt");
            let mut dialog = rfd::FileDialog::new().set_file_name(name);
            if let Some(parent) = self.document.file.as_ref().and_then(|f| f.path.parent()) {
                dialog = dialog.set_directory(parent);
            }
            let Some(path) = dialog.save_file() else {
                return false;
            };
            if self.document.file.as_ref().is_some_and(|f| {
                let chosen = std::fs::canonicalize(&path).ok();
                chosen.is_some() && chosen == std::fs::canonicalize(&f.path).ok()
            }) {
                return self.save(false);
            }
            let destination = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if self
                .other_documents
                .iter()
                .any(|d| d.file.as_ref().is_some_and(|f| f.path == destination))
            {
                self.error =
                    Some("That file is already open. Switch to it or choose another name.".into());
                return false;
            }
            // Load the chosen destination before writing to retain conflict protection.
            match FileState::load(&path) {
                Ok((mut file, _)) => match file.save(&self.document.text) {
                    Ok(()) => self.document.file = Some(file),
                    Err(e) => {
                        self.error = Some(e.to_string());
                        return false;
                    }
                },
                Err(e) => {
                    self.error = Some(e.to_string());
                    return false;
                }
            }
        } else if let Some(file) = &mut self.document.file
            && let Err(e) = file.save(&self.document.text)
        {
            self.error = Some(e.to_string());
            return false;
        }
        self.document.dirty = false;
        self.title_dirty = true;
        if let Some(file) = &self.document.file {
            self.recent.record(file.path.clone());
        }
        self.message = "Saved".into();
        self.browser.refresh();
        true
    }
    fn request(&mut self, action: Action, ctx: &egui::Context) {
        if matches!(action, Action::Quit) {
            let dirty = std::iter::once(&self.document)
                .chain(&self.other_documents)
                .find(|d| d.dirty && !self.quit_discarded.contains(&d.id))
                .map(|d| d.id);
            if let Some(id) = dirty {
                self.switch_document(id);
                self.pending = Some(action);
            } else {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else if matches!(action, Action::Close) && self.document.dirty {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }
    fn perform(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Quit => self.request(Action::Quit, ctx),
            Action::Close => {
                self.document = self.other_documents.pop().unwrap_or_else(|| {
                    let document = Document::blank(self.next_id, false);
                    self.next_id += 1;
                    document
                });
                self.focus = true;
                self.title_dirty = true;
                self.refresh();
                self.matches.clear();
                self.preview_cache = markdown::Cache::default();
            }
            Action::New => {
                let document = Document::blank(self.next_id, false);
                self.next_id += 1;
                let previous = std::mem::replace(&mut self.document, document);
                self.other_documents.push(previous);
                self.reset_editor();
                self.refresh();
            }
            Action::Open(path) => {
                if let Some(path) = path {
                    self.load(path);
                } else if let Some(paths) = rfd::FileDialog::new().pick_files() {
                    for path in paths {
                        self.load(path);
                    }
                }
            }
        }
    }
    fn search(&mut self) {
        self.matches.clear();
        self.match_index = 0;
        if !self.query.is_empty() {
            // ASCII folding keeps byte offsets valid even in mixed Unicode documents.
            // Unicode letters retain their exact case; the UI calls this out.
            if self.case_sensitive {
                self.matches.extend(
                    self.document
                        .text
                        .match_indices(&self.query)
                        .map(|(i, s)| i..i + s.len()),
                );
            } else {
                let text = self.document.text.to_ascii_lowercase();
                let query = self.query.to_ascii_lowercase();
                self.matches
                    .extend(text.match_indices(&query).map(|(i, s)| i..i + s.len()));
            }
        }
        self.search_dirty = false;
    }
    fn find_next(&mut self, previous: bool) {
        if self.search_dirty {
            self.search();
        }
        if self.matches.is_empty() {
            self.message = "No matches".into();
            return;
        }
        self.reveal_source();
        let cursor = self.document.selection.end;
        self.match_index = if previous {
            self.matches
                .iter()
                .rposition(|r| r.start < self.document.selection.start)
                .unwrap_or(self.matches.len() - 1)
        } else {
            self.matches
                .iter()
                .position(|r| r.start >= cursor && *r != self.document.selection)
                .unwrap_or(0)
        };
        self.document.pending_selection = Some(self.matches[self.match_index].clone());
        self.focus = true;
    }
    fn checkpoint(&self, ctx: &egui::Context) {
        let mut state = TextEdit::load_state(ctx, self.editor_id()).unwrap_or_default();
        let start = self.document.text[..self.document.selection.start]
            .chars()
            .count();
        let end = self.document.text[..self.document.selection.end]
            .chars()
            .count();
        let mut undoer = state.undoer();
        undoer.add_undo(&(
            CCursorRange::two(CCursor::new(start), CCursor::new(end)),
            self.document.text.clone(),
        ));
        state.set_undoer(undoer);
        state.store(ctx, self.editor_id());
    }
    fn replace(&mut self, all: bool, ctx: &egui::Context) {
        if self.document.read_only || self.query.is_empty() {
            return;
        }
        self.reveal_source();
        if self.search_dirty {
            self.search();
        }
        if all {
            self.checkpoint(ctx);
            for range in self.matches.iter().rev() {
                self.document
                    .text
                    .replace_range(range.clone(), &self.replacement);
            }
            self.document.pending_selection = Some(0..0);
            self.document.selection = 0..0;
            self.changed();
        } else if self.matches.contains(&self.document.selection) {
            self.checkpoint(ctx);
            let start = self.document.selection.start;
            self.document
                .text
                .replace_range(self.document.selection.clone(), &self.replacement);
            self.document.selection = start..start + self.replacement.len();
            self.changed();
            self.find_next(false);
        } else {
            self.find_next(false);
        }
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let command = Modifiers::COMMAND;
        let shift = Modifiers {
            shift: true,
            ..command
        };
        let consume = |m, k| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if consume(shift, Key::B) {
            self.sidebar_visible = !self.sidebar_visible;
        }
        if consume(command, Key::Comma) {
            self.text_options_open = !self.text_options_open;
        }
        if consume(
            Modifiers {
                ctrl: true,
                shift: true,
                ..Modifiers::NONE
            },
            Key::Tab,
        ) {
            self.cycle_document(true);
        } else if consume(Modifiers::CTRL, Key::Tab) {
            self.cycle_document(false);
        }
        if consume(shift, Key::S) {
            self.save(true);
        } else if consume(command, Key::S) {
            self.save(false);
        }
        if consume(command, Key::O) {
            self.request(Action::Open(None), ctx);
        }
        if consume(command, Key::N) {
            self.request(Action::New, ctx);
        }
        if consume(command, Key::W) {
            self.request(Action::Close, ctx);
        }
        if consume(command, Key::Q) {
            self.request(Action::Quit, ctx);
        }
        if consume(command, Key::F) {
            self.focus_find(ctx);
        }
        if consume(shift, Key::G) {
            self.find_next(true);
        } else if consume(command, Key::G) {
            self.find_next(false);
        }
        if consume(command, Key::L) {
            self.goto_open = true;
        }
        if consume(command, Key::P) {
            self.set_view(self.document.view.next());
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            self.help = !self.help;
        }
        if consume(command, Key::Plus) || consume(command, Key::Equals) {
            self.font_size = (self.font_size + 1.0).min(32.0);
        }
        if consume(command, Key::Minus) {
            self.font_size = (self.font_size - 1.0).max(10.0);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.find_open = false;
            self.goto_open = false;
            self.help = false;
            self.cheatsheet = false;
            self.text_options_open = false;
            self.focus = true;
        }
    }
    fn menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::MenuBar::new().ui(ui, |ui| {
            if design::icon_button(ui, Icon::Sidebar, "Toggle sidebar · ⌘⇧B").clicked() {
                self.sidebar_visible = !self.sidebar_visible;
            }
            ui.add_space(4.0);
            ui.menu_button("File", |ui| {
                if ui
                    .add(egui::Button::new("New").shortcut_text("⌘N"))
                    .clicked()
                {
                    self.request(Action::New, ctx);
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Open…").shortcut_text("⌘O"))
                    .clicked()
                {
                    self.request(Action::Open(None), ctx);
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.document.read_only,
                        egui::Button::new("Save").shortcut_text("⌘S"),
                    )
                    .clicked()
                {
                    self.save(false);
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.document.read_only,
                        egui::Button::new("Save As…").shortcut_text("⇧⌘S"),
                    )
                    .clicked()
                {
                    self.save(true);
                    ui.close();
                }
                ui.menu_button("Open Recent", |ui| {
                    let mut selected = None;
                    if self.recent.paths.is_empty() {
                        ui.weak("No recent files");
                    }
                    for path in &self.recent.paths {
                        if ui.button(path.display().to_string()).clicked() {
                            selected = Some(path.clone());
                        }
                    }
                    if !self.recent.paths.is_empty() {
                        ui.separator();
                        if ui.button("Clear Recent Files").clicked() {
                            self.recent.paths.clear();
                            ui.close();
                        }
                    }
                    if let Some(path) = selected {
                        self.open_recent(path);
                        ui.close();
                    }
                });
                ui.separator();
                if ui
                    .add(egui::Button::new("Close File").shortcut_text("⌘W"))
                    .clicked()
                {
                    self.request(Action::Close, ctx);
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Quit txt").shortcut_text("⌘Q"))
                    .clicked()
                {
                    self.request(Action::Quit, ctx);
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                for (name, key, shift) in [
                    ("Undo", Key::Z, false),
                    ("Redo", Key::Z, true),
                    ("Cut", Key::X, false),
                    ("Copy", Key::C, false),
                    ("Paste", Key::V, false),
                    ("Select all", Key::A, false),
                ] {
                    let shortcut = match (key, shift) {
                        (Key::Z, true) => "⇧⌘Z",
                        (Key::Z, false) => "⌘Z",
                        (Key::X, _) => "⌘X",
                        (Key::C, _) => "⌘C",
                        (Key::V, _) => "⌘V",
                        _ => "⌘A",
                    };
                    if ui
                        .add_enabled(
                            // These act on the source, which Preview hides.
                            self.document.view != View::Preview,
                            egui::Button::new(name).shortcut_text(shortcut),
                        )
                        .clicked()
                    {
                        self.focus = true;
                        // Clipboard operations use egui's native integration; paste uses the platform clipboard.
                        match key {
                            Key::C => ctx.copy_text(
                                self.document.text[self.document.selection.clone()].into(),
                            ),
                            Key::X if !self.document.read_only => {
                                self.checkpoint(ctx);
                                ctx.copy_text(
                                    self.document.text[self.document.selection.clone()].into(),
                                );
                                self.document
                                    .text
                                    .replace_range(self.document.selection.clone(), "");
                                self.document.selection =
                                    self.document.selection.start..self.document.selection.start;
                                self.document.pending_selection =
                                    Some(self.document.selection.clone());
                                self.changed();
                            }
                            Key::V if !self.document.read_only => {
                                if let Ok(mut clipboard) = arboard_clipboard()
                                    && let Ok(text) = clipboard.get_text()
                                {
                                    ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
                                }
                            }
                            Key::A => {
                                self.document.pending_selection = Some(0..self.document.text.len())
                            }
                            Key::Z => ctx.input_mut(|i| {
                                i.events.push(egui::Event::Key {
                                    key,
                                    physical_key: None,
                                    pressed: true,
                                    repeat: false,
                                    modifiers: Modifiers {
                                        command: true,
                                        mac_cmd: cfg!(target_os = "macos"),
                                        ctrl: !cfg!(target_os = "macos"),
                                        shift,
                                        ..Default::default()
                                    },
                                })
                            }),
                            _ => {}
                        }
                        ui.close();
                    }
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Find…").shortcut_text("⌘F"))
                    .clicked()
                {
                    self.focus_find(ctx);
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Go to Line…").shortcut_text("⌘L"))
                    .clicked()
                {
                    self.goto_open = true;
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.sidebar_visible, "Show Sidebar   ⌘⇧B");
                ui.separator();
                for (view, label) in [
                    (View::Editor, "Editor"),
                    (View::Split, "Split"),
                    (View::Preview, "Preview"),
                ] {
                    if ui.radio(self.document.view == view, label).clicked() {
                        self.set_view(view);
                        ui.close();
                    }
                }
                ui.weak("⌘P switches views");
                ui.separator();
                if ui
                    .add(egui::Button::new("Settings…").shortcut_text("⌘,"))
                    .clicked()
                {
                    self.text_options_open = true;
                    ui.close();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui
                    .add(egui::Button::new("Keyboard Shortcuts").shortcut_text("F1"))
                    .clicked()
                {
                    self.help = true;
                    ui.close();
                }
                if ui.button("Markdown Cheatsheet").clicked() {
                    self.cheatsheet = true;
                    self.cheatsheet_copied = None;
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let response = ui
                    .add(egui::Button::new("Settings").frame(false))
                    .on_hover_text("Settings · ⌘,");
                if response.clicked() {
                    self.text_options_open = !self.text_options_open;
                }
                let mut open = self.text_options_open;
                egui::Popup::from_response(&response)
                    .open_bool(&mut open)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .layout(egui::Layout::top_down(egui::Align::Min))
                    .show(|ui| self.text_options(ui));
                self.text_options_open = open;
                ui.separator();
                // Laid out right to left.
                for (view, label, hint) in [
                    (View::Preview, "Preview", "Rendered Markdown only · ⌘P"),
                    (View::Split, "Split", "Markdown beside the editor · ⌘P"),
                    (View::Editor, "Editor", "Editor only · ⌘P"),
                ] {
                    if ui
                        .selectable_label(self.document.view == view, label)
                        .on_hover_text(hint)
                        .clicked()
                    {
                        self.set_view(view);
                    }
                }
                if design::icon_button(ui, Icon::Search, "Find in document · ⌘F").clicked() {
                    self.focus_find(ctx);
                }
            });
        });
    }
}
/// Source code, configuration and data tables, where names are not prose.
#[cfg(target_os = "macos")]
const NOT_PROSE: &str = " asm awk bash bat c cc cfg cjs clj cmake conf cpp cs css csv cxx dart \
    diff ex exs f f03 f90 f95 fish for fs go gradle groovy h hh hpp hs htm html ini ipynb java jl \
    js json jsonl jsx kt less lock lua m mjs mk ml mm nim patch php pl plist pm pro ps1 py pyi \
    pyw r rb rs sass scala scss sh sql svelte svg swift tcl tex toml ts tsv tsx v vb vim vue xml \
    yaml yml zig zsh ";

/// Whether a document is prose, going by its name and any `#!` first line.
#[cfg(target_os = "macos")]
fn is_prose(path: Option<&Path>, text: &str) -> bool {
    let code = path.is_some_and(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        matches!(&*name, "Makefile" | "Dockerfile" | "CMakeLists.txt")
            || path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                NOT_PROSE
                    .split_whitespace()
                    .any(|known| e.eq_ignore_ascii_case(known))
            })
    });
    !code && !text.starts_with("#!")
}
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}
/// The path as text, with the home folder shortened to `~`.
fn display_path(path: &Path, home: Option<&Path>) -> String {
    match home
        .filter(|h| !h.as_os_str().is_empty())
        .and_then(|h| path.strip_prefix(h).ok())
    {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}
/// Drops characters from the start until `fits`, so the filename stays visible.
fn elide_start(text: &str, fits: impl Fn(&str) -> bool) -> Option<String> {
    if fits(text) {
        return Some(text.to_owned());
    }
    let starts: Vec<_> = text.char_indices().map(|(i, _)| i).skip(1).collect();
    let at = starts.partition_point(|&i| !fits(&format!("…{}", &text[i..])));
    starts.get(at).map(|&i| format!("…{}", &text[i..]))
}
// Kept behind a small helper so native clipboard failures are harmless.
fn arboard_clipboard() -> Result<arboard::Clipboard, arboard::Error> {
    arboard::Clipboard::new()
}
impl App {
    fn draw(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.rename = None;
            self.request(Action::Quit, ctx);
        }
        if self.actions_enabled() {
            self.shortcuts(ctx);
        }
        let palette = design::apply(ctx, self.appearance);
        if self.last_appearance != Some(self.appearance) {
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(match self.appearance {
                Appearance::System => egui::SystemTheme::SystemDefault,
                Appearance::Light => egui::SystemTheme::Light,
                Appearance::Dark => egui::SystemTheme::Dark,
            }));
            self.last_appearance = Some(self.appearance);
        }
        if self.title_dirty {
            let name = self.document.name();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "{}{} — txt",
                if self.document.dirty { "● " } else { "" },
                name
            )));
            self.title_dirty = false;
        }
        if self.actions_enabled() {
            let dropped: Vec<_> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            for path in dropped {
                self.load(path);
            }
        }
        egui::TopBottomPanel::top("toolbar")
            .frame(palette.frame())
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.actions_enabled(), |ui| self.menu(ui, ctx));
            });
        if self.find_open {
            egui::TopBottomPanel::top("search")
                .frame(palette.frame())
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Find");
                        let response = ui.add(
                            TextEdit::singleline(&mut self.query)
                                .id(Id::new("find"))
                                .desired_width(190.0),
                        );
                        if response.changed() {
                            self.search_dirty = true;
                        }
                        let enter = response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if ui
                        .checkbox(&mut self.case_sensitive, "Match case")
                        .on_hover_text(
                            "When off, case folding applies to A–Z. Other scripts match exactly.",
                        )
                        .changed()
                    {
                        self.search_dirty = true;
                    }
                        if ui.button("Previous").clicked() {
                            self.find_next(true);
                        }
                        if ui.button("Next").clicked() || enter {
                            self.find_next(false);
                        }
                        if self.search_dirty {
                            self.search();
                        }
                        ui.label(
                            RichText::new(if self.matches.is_empty() && !self.query.is_empty() {
                                "No matches".into()
                            } else if self.matches.len() == 1 {
                                "1 match".into()
                            } else {
                                format!("{} matches", self.matches.len())
                            })
                            .color(palette.secondary),
                        );
                        ui.checkbox(&mut self.show_replace, "Replace");
                        if ui.small_button("×").clicked() {
                            self.find_open = false;
                            self.focus = true;
                        }
                    });
                    if self.show_replace {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Replace");
                            ui.add(
                                TextEdit::singleline(&mut self.replacement).desired_width(170.0),
                            );
                            if ui
                                .add_enabled(!self.document.read_only, egui::Button::new("Replace"))
                                .clicked()
                            {
                                self.replace(false, ctx);
                            }
                            if ui
                                .add_enabled(
                                    !self.document.read_only,
                                    egui::Button::new("Replace all"),
                                )
                                .clicked()
                            {
                                self.replace(true, ctx);
                            }
                        });
                    }
                });
        }
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(palette.chrome)
                    .inner_margin(egui::Margin::symmetric(16, 3)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
                ui.visuals_mut().override_text_color = Some(palette.secondary);
                ui.horizontal(|ui| {
                    let at = self.document.selection.end.min(self.document.text.len());
                    let prefix = &self.document.text[..at];
                    let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
                    let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
                    ui.label(format!("Ln {line}, Col {column}"));
                    ui.separator();
                    ui.label(format!(
                        "{} lines  ·  {} words",
                        self.document.lines, self.document.words
                    ));
                    ui.separator();
                    ui.label(if self.document.dirty {
                        "Edited"
                    } else {
                        &self.message
                    });
                    if !self.document.selection.is_empty() {
                        ui.separator();
                        ui.label(format!(
                            "{} selected",
                            self.document.text[self.document.selection.clone()]
                                .chars()
                                .count()
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label("UTF-8");
                        self.status_path(ui);
                    });
                });
            });
        self.sidebar(ctx, palette);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.canvas).inner_margin(16))
            .show(ctx, |ui| {
                let char_width =
                    ui.fonts_mut(|f| f.glyph_width(&FontId::monospace(self.font_size), 'M'));
                let available = ui.available_width();
                let view = self.document.view;
                // Both panes share this width, and neither can be dragged shut.
                let shared = (available - 24.0).max(0.0);
                let min_pane = (shared * 0.5).min(160.0);
                let left = ui.max_rect().left();
                let editor_width = if view == View::Split {
                    (shared * self.split).clamp(min_pane, shared - min_pane)
                } else {
                    available
                };
                ui.horizontal_top(|ui| {
                    if view != View::Preview {
                        ui.allocate_ui_with_layout(
                            Vec2::new(editor_width, ui.available_height()),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(editor_width);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("DOCUMENT").small().color(palette.secondary),
                                    )
                                    .on_hover_text(
                                        self.document.file.as_ref().map_or_else(
                                            || "Unsaved document".into(),
                                            |f| f.path.display().to_string(),
                                        ),
                                    );
                                    if self.document.read_only {
                                        ui.label(
                                            RichText::new("Read Only")
                                                .small()
                                                .color(palette.secondary),
                                        );
                                    }
                                });
                                if self.document.text.is_empty() && self.document.file.is_none() {
                                    ui.label(
                                        RichText::new("Open a file with ⌘O, or drop files here.")
                                            .small()
                                            .color(palette.secondary),
                                    );
                                }
                                let gutter = if self.line_numbers {
                                    design::gutter_width(ui, self.document.lines, self.font_size)
                                } else {
                                    0.0
                                };
                                let target = (self.columns as f32 * char_width)
                                    .min((editor_width - gutter - 30.0).max(char_width));
                                let mut text_area = ui.available_rect_before_wrap();
                                let gutter_painter =
                                    ui.painter_at(text_area.with_max_x(text_area.left() + gutter));
                                text_area.min.x += gutter;
                                ui.scope_builder(
                                    egui::UiBuilder::new().max_rect(text_area),
                                    |ui| {
                                        egui::ScrollArea::both()
                                            .id_salt(("editor-scroll", self.document.id))
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                let editor_id = self.editor_id();
                                                let highlighting = self.find_open
                                                    && !self.search_dirty
                                                    && !self.matches.is_empty();
                                                if highlighting
                                                    && self.matches.get(self.match_index)
                                                        == Some(&self.document.selection)
                                                {
                                                    ui.visuals_mut().selection.bg_fill =
                                                        palette.selected_match;
                                                }
                                                let mut build =
                                                    |buffer: &mut dyn egui::TextBuffer| {
                                                        let mut layout = design::editor_layout(
                                                            if highlighting {
                                                                &self.matches
                                                            } else {
                                                                &[]
                                                            },
                                                            self.wrap,
                                                            self.font_size,
                                                            palette,
                                                        );
                                                        let mut editor =
                                                            TextEdit::multiline(buffer)
                                                                .id(editor_id)
                                                                .font(FontId::monospace(
                                                                    self.font_size,
                                                                ))
                                                                .frame(false)
                                                                .hint_text("Start writing…")
                                                                .lock_focus(true)
                                                                .desired_width(if self.wrap {
                                                                    target
                                                                } else {
                                                                    f32::INFINITY
                                                                })
                                                                .desired_rows(30)
                                                                .cursor_at_end(false);
                                                        if highlighting || !self.wrap {
                                                            editor = editor.layouter(&mut layout);
                                                        }
                                                        editor.show(ui)
                                                    };
                                                let mut output = if self.document.read_only {
                                                    build(&mut self.document.text.as_str())
                                                } else {
                                                    build(&mut self.document.text)
                                                };
                                                if self.focus {
                                                    output.response.request_focus();
                                                    self.focus = false;
                                                }
                                                if output.response.changed() {
                                                    self.changed();
                                                }
                                                if self.wrap {
                                                    design::wrap_guide(
                                                        ui.painter(),
                                                        output.galley_pos.x + target + 1.0,
                                                        palette,
                                                    );
                                                }
                                                links::show(
                                                    ui,
                                                    &output,
                                                    &self.links,
                                                    palette.accent,
                                                );
                                                #[cfg(target_os = "macos")]
                                                let file = self.document.file.as_ref();
                                                #[cfg(target_os = "macos")]
                                                let correction = if self.check_spelling
                                                    && is_prose(
                                                        file.map(|f| f.path.as_path()),
                                                        &self.document.text,
                                                    ) {
                                                    self.spelling.show(
                                                        ui,
                                                        &output,
                                                        &self.document.text,
                                                        self.document.read_only,
                                                    )
                                                } else {
                                                    None
                                                };
                                                if self.line_numbers {
                                                    design::line_numbers(
                                                        &gutter_painter,
                                                        &output.galley,
                                                        output.galley_pos,
                                                        self.font_size,
                                                        palette,
                                                    );
                                                }
                                                #[cfg(target_os = "macos")]
                                                if let Some((range, choice)) = correction {
                                                    let end = range.start + choice.len();
                                                    self.document
                                                        .text
                                                        .replace_range(range, &choice);
                                                    self.document.pending_selection =
                                                        Some(end..end);
                                                    self.focus = true;
                                                    self.changed();
                                                    ctx.request_repaint();
                                                    return;
                                                }
                                                if let Some(range) =
                                                    self.document.pending_selection.take()
                                                {
                                                    let start = self.document.text[..range
                                                        .start
                                                        .min(self.document.text.len())]
                                                        .chars()
                                                        .count();
                                                    let end = self.document.text
                                                        [..range.end.min(self.document.text.len())]
                                                        .chars()
                                                        .count();
                                                    output.state.cursor.set_char_range(Some(
                                                        CCursorRange::two(
                                                            CCursor::new(start),
                                                            CCursor::new(end),
                                                        ),
                                                    ));
                                                    output.state.store(ctx, self.editor_id());
                                                    self.document.selection = range;
                                                    let cursor = CCursor::new(end);
                                                    let rect = output
                                                        .galley
                                                        .pos_from_cursor(cursor)
                                                        .translate(output.galley_pos.to_vec2());
                                                    ui.scroll_to_rect(
                                                        rect,
                                                        Some(egui::Align::Center),
                                                    );
                                                    ctx.request_repaint();
                                                } else if let Some(range) = output.cursor_range {
                                                    let [a, b] = range.sorted_cursors();
                                                    let byte = |n| {
                                                        self.document
                                                            .text
                                                            .char_indices()
                                                            .nth(n)
                                                            .map_or(
                                                                self.document.text.len(),
                                                                |(i, _)| i,
                                                            )
                                                    };
                                                    self.document.selection =
                                                        byte(a.index)..byte(b.index);
                                                }
                                            });
                                    },
                                );
                            },
                        );
                    }
                    if view == View::Split {
                        let handle = design::split_handle(ui, palette);
                        if handle.double_clicked() {
                            self.split = 0.5;
                        } else if handle.dragged()
                            && shared > 0.0
                            && let Some(pointer) = handle.interact_pointer_pos()
                        {
                            let width = pointer.x - left - 12.0;
                            self.split = width.clamp(min_pane, shared - min_pane) / shared;
                            ctx.request_repaint();
                        }
                    }
                    if view != View::Editor {
                        let preview_width = if view == View::Split {
                            shared - editor_width
                        } else {
                            available
                        };
                        ui.allocate_ui_with_layout(
                            Vec2::new(preview_width, ui.available_height()),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(preview_width);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("MARKDOWN PREVIEW").small().weak());
                                });
                                // Tables can be wider than the pane.
                                egui::ScrollArea::both()
                                    .id_salt(("preview-scroll", self.document.id))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        markdown::render(
                                            ui,
                                            &mut self.preview_cache,
                                            &self.document.text,
                                            self.font_size,
                                        );
                                    });
                            },
                        );
                    }
                });
            });
        if self.goto_open {
            egui::Window::new("Go to line")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let response = ui.text_edit_singleline(&mut self.goto);
                    response.request_focus();
                    if (ui.button("Go").clicked()
                        || (response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                        && let Ok(line) = self.goto.parse::<usize>()
                    {
                        let at = if line <= 1 {
                            0
                        } else {
                            self.document
                                .text
                                .match_indices('\n')
                                .nth(line - 2)
                                .map_or(self.document.text.len(), |(i, _)| i + 1)
                        };
                        self.document.pending_selection = Some(at..at);
                        self.reveal_source();
                        self.goto_open = false;
                        self.focus = true;
                    }
                });
        }
        let hovered_files = ctx.input(|i| i.raw.hovered_files.len());
        if hovered_files > 0 && self.actions_enabled() {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::new("file-drop"),
            ));
            let rect = ctx.content_rect().shrink(16.0);
            painter.rect_filled(rect, 8, palette.canvas.linear_multiply(0.96));
            painter.rect_stroke(
                rect,
                8,
                egui::Stroke::new(1.5, palette.accent),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!(
                    "Release to open {} file{}",
                    hovered_files,
                    if hovered_files == 1 { "" } else { "s" }
                ),
                FontId::proportional(20.0),
                palette.accent,
            );
        }
        if self.help {
            egui::Window::new("txt · Keyboard shortcuts").open(&mut self.help).show(ctx,|ui| {
                ui.label("Use ⌘ on macOS, Ctrl on other platforms."); ui.separator();
                for (key,action) in [("⌘N / ⌘O","New / Open"),("⌘S / ⇧⌘S","Save / Save as"),("⌘Z / ⇧⌘Z","Undo / Redo"),("⌘X / ⌘C / ⌘V","Cut / Copy / Paste"),("⌘A","Select all"),("⌘F","Find and replace"),("⌘G / ⇧⌘G","Next / Previous match"),("⌘L","Go to line"),("⌘P","Switch Editor / Split / Preview"),("⌘⇧B","Show / hide sidebar"),("Ctrl+Tab / ⇧Ctrl+Tab","Next / previous document"),("⌘,","Settings"),("⌘+ / ⌘−","Font size"),("⌘W / ⌘Q","Close file / Quit"),("Esc","Close search / dialog"),("F1","Help")] { ui.horizontal(|ui| {ui.monospace(key);ui.label(action);}); }
                ui.separator(); ui.label("Drag files into the window to open them. Soft wrapping changes display only; saved lines stay intact.");
            });
        }
        if self.cheatsheet {
            let mut copied = None;
            egui::Window::new("Markdown Cheatsheet")
                .open(&mut self.cheatsheet)
                .default_size([640.0, 520.0])
                .min_width(520.0)
                .vscroll(true)
                .show(ctx, |ui| {
                    ui.label(match self.cheatsheet_copied {
                        Some(name) => format!("Copied: {name}. Paste it into your document."),
                        None => "Click an example to copy it.".into(),
                    });
                    copied = markdown::cheatsheet(ui, &mut self.cheatsheet_cache);
                });
            if let Some((name, source)) = copied {
                ctx.copy_text(source.into());
                self.cheatsheet_copied = Some(name);
                // Return to the editor, ready to paste.
                self.focus = true;
            }
        }
        self.rename_dialog(ctx);
        if let Some(action) = self.pending.clone() {
            let modal = egui::Modal::new(Id::new("unsaved")).show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("Save your changes?");
                ui.label(format!("{} has unsaved changes.", self.document.name()));
                ui.label(
                    RichText::new("Your changes will be lost if you close without saving.")
                        .small()
                        .weak(),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Don't Save").clicked() {
                        self.pending = None;
                        if matches!(action, Action::Quit) {
                            self.quit_discarded.insert(self.document.id);
                        }
                        self.perform(action.clone(), ctx);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save = ui.add(
                            egui::Button::new(RichText::new("Save").color(Color32::WHITE))
                                .fill(palette.accent),
                        );
                        let enter = self.error.is_none()
                            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                        if (save.clicked() || enter) && self.save(false) {
                            self.pending = None;
                            self.perform(action.clone(), ctx);
                        }
                        if ui.button("Cancel").clicked() {
                            self.pending = None;
                            self.quit_discarded.clear();
                        }
                    });
                });
            });
            if modal.should_close() && self.error.is_none() {
                self.pending = None;
                self.quit_discarded.clear();
                self.focus = true;
            }
        }
        if let Some(error) = self.error.clone() {
            egui::Modal::new(Id::new("error")).show(ctx, |ui| {
                ui.heading("Could not complete action");
                ui.label(error);
                if ui.button("OK").clicked() {
                    self.error = None;
                }
            });
        }
    }
}
impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "recent-files", &self.recent);
        if self.browser.active {
            eframe::set_value(storage, "folder-view", &self.browser.saved());
        }
        eframe::set_value(
            storage,
            "display-preferences",
            &DisplayPreferences {
                check_spelling: self.check_spelling,
                line_numbers: self.line_numbers,
                split: self.split,
                appearance: self.appearance,
                sidebar_visible: self.sidebar_visible,
                wrap: self.wrap,
                columns: self.columns,
                font_size: self.font_size,
            },
        );
    }
    fn persist_egui_memory(&self) -> bool {
        false
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        if self.actions_enabled() && !self.closing {
            for event in finder::events(ctx) {
                match event {
                    finder::Event::Spelling(rev, pairs) => self.receive_spelling(rev, pairs),
                    finder::Event::Open(path) => {
                        self.open_recent(path);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    finder::Event::Error(message) => self.error = Some(message),
                    finder::Event::Success(message) => self.message = message,
                }
            }
        }
        self.draw(ctx);
    }
}
fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/txt.png"))
                    .expect("valid txt application icon"),
            )
            .with_inner_size([1100.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_app_id("txt"),
        persist_window: true,
        vsync: true,
        ..Default::default()
    }
}
fn main() -> ExitCode {
    let mut paths = Vec::new();
    let mut columns = 72;
    let mut wrap_override = false;
    let mut read_only = false;
    let mut preview = false;
    let mut args = std::env::args_os().skip(1);
    let mut positional = false;
    while let Some(arg) = args.next() {
        let value = arg.to_string_lossy();
        match value.as_ref() {
            "--help" | "-h" if !positional => {
                println!(
                    "txt {} — a standalone text and Markdown editor\n\nUsage: txt [OPTIONS] [FILE ...]\n\n  --wrap N       Soft-wrap columns (20–240, default 72)\n  --preview      Show Markdown preview\n  --read-only    Disable editing and saving\n  --version      Print version\n  --help         Show help\n\nRun with no file for a new document. A missing file is created on Save.",
                    env!("CARGO_PKG_VERSION")
                );
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" if !positional => {
                println!("txt {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--" if !positional => positional = true,
            "--preview" if !positional => preview = true,
            "--read-only" if !positional => read_only = true,
            "--wrap" if !positional => {
                wrap_override = true;
                columns = args
                    .next()
                    .and_then(|a| a.to_str().and_then(|s| s.parse().ok()))
                    .unwrap_or(0);
                if !(20..=240).contains(&columns) {
                    eprintln!("txt: --wrap requires a number from 20 to 240");
                    return ExitCode::FAILURE;
                }
            }
            _ if !positional && value.starts_with('-') => {
                eprintln!("txt: unknown option {value}");
                return ExitCode::FAILURE;
            }
            _ => {
                paths.push(PathBuf::from(arg));
            }
        }
    }
    #[cfg(target_os = "macos")]
    finder::install();
    let options = native_options();
    match eframe::run_native(
        "txt",
        options,
        Box::new(move |cc| {
            design::install_fonts(&cc.egui_ctx);
            let mut app = App::new(None, columns, read_only, preview);
            app.restore_recent(cc.storage);
            app.browser.active = true;
            if let Some(saved) = cc.storage.and_then(|s| eframe::get_value(s, "folder-view")) {
                app.browser.restore(saved);
            }
            if wrap_override {
                app.columns = columns;
                app.wrap = true;
            }
            for path in paths {
                app.load(path);
            }
            Ok(Box::new(app))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("txt: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1100.0, 800.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        )
    }
    fn label_position(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.text().trim() == label => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|s| find(&s.shape, label))
    }

    #[test]
    fn recent_files_starts_collapsed_below_open_files() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md");
        app.recent.record(path);
        frame(&mut app, &ctx, vec![]);
        let output = frame(&mut app, &ctx, vec![]);
        let recent = label_position(&output, "RECENT FILES").unwrap();
        let open = label_position(&output, "OPEN FILES").unwrap();
        assert!(recent.y > open.y);
        assert!(label_position(&output, "README.md").is_none());
        click_label(&mut app, &ctx, "RECENT FILES");
        for _ in 0..15 {
            frame(&mut app, &ctx, vec![]);
        }
        click_label(&mut app, &ctx, "README.md");
        assert_eq!(app.document.name(), "README.md");
    }

    #[test]
    fn line_numbers_follow_source_lines_and_can_be_hidden() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.appearance = Appearance::Light;
        // Line 2 wraps onto several rows; the trailing newline makes line 4.
        app.document.text = format!("first\n{}\nthird\n", "word ".repeat(60));
        app.refresh();
        let secondary = Palette::new(false).secondary;
        let numbers = |output: &egui::FullOutput| -> Vec<(String, egui::Rect)> {
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t)
                        if t.galley.text().parse::<usize>().is_ok()
                            && t.galley.job.sections[0].format.color == secondary =>
                    {
                        Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect()
        };
        let editor = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().starts_with("first") => {
                        Some((t.pos, t.galley.clone()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        frame(&mut app, &ctx, vec![]);
        let output = frame(&mut app, &ctx, vec![]);
        let shown = numbers(&output);
        let labels: Vec<_> = shown.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(labels, ["1", "2", "3", "4"]);
        let (pos, galley) = editor(&output);
        assert!(galley.rows.len() > 5, "line 2 should wrap");
        let starts = [0, 1, galley.rows.len() - 2, galley.rows.len() - 1];
        for ((_, rect), row) in shown.iter().zip(starts) {
            assert!(rect.right() < pos.x);
            let y = pos.y + galley.rows[row].rect().center().y;
            assert!((rect.center().y - y).abs() < 4.0);
        }
        // In a long document, numbers stay beside their lines after scrolling.
        app.document.text = format!("first{}", "\nline".repeat(299));
        app.refresh();
        frame(&mut app, &ctx, vec![]);
        let end = app.document.text.len();
        app.document.pending_selection = Some(end..end);
        for _ in 0..60 {
            frame(&mut app, &ctx, vec![]);
        }
        let output = frame(&mut app, &ctx, vec![]);
        let shown = numbers(&output);
        let (pos, galley) = editor(&output);
        assert_eq!(shown.last().unwrap().0, "300");
        assert!(shown[0].0.parse::<usize>().unwrap() > 200);
        for (text, rect) in &shown {
            let row = text.parse::<usize>().unwrap() - 1;
            assert!(rect.right() < pos.x);
            let y = pos.y + galley.rows[row].rect().center().y;
            assert!((rect.center().y - y).abs() < 4.0);
        }
        app.line_numbers = false;
        let output = frame(&mut app, &ctx, vec![]);
        assert!(numbers(&output).is_empty());
    }

    #[test]
    fn command_click_opens_links_and_plain_click_only_moves_the_cursor() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.document.text = "The cart:\nhttps://example.com/short/08 and more".into();
        app.refresh();
        frame(&mut app, &ctx, vec![]);
        let output = frame(&mut app, &ctx, vec![]);
        let (origin, galley) = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("The cart") => {
                    Some((t.pos, t.galley.clone()))
                }
                _ => None,
            })
            .unwrap();
        let at = |index| {
            origin
                + galley
                    .pos_from_cursor(CCursor::new(index))
                    .center()
                    .to_vec2()
        };
        // Clicks at a character and returns the address opened, if any.
        let click = |app: &mut App, index, modifiers| {
            let pos = at(index);
            let mut opened = None;
            for pressed in [true, false] {
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(1100.0, 800.0),
                        )),
                        modifiers,
                        events: vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers,
                            },
                        ],
                        ..Default::default()
                    },
                    |ctx| app.draw(ctx),
                );
                for command in output.platform_output.commands {
                    if let egui::OutputCommand::OpenUrl(open) = command {
                        assert!(opened.replace(open.url).is_none());
                    }
                }
            }
            opened
        };
        assert_eq!(click(&mut app, 20, Modifiers::NONE), None);
        assert_eq!(app.document.selection, 20..20);
        assert_eq!(
            click(&mut app, 20, Modifiers::COMMAND).as_deref(),
            Some("https://example.com/short/08")
        );
        // Ordinary text next to the link does nothing.
        assert_eq!(click(&mut app, 42, Modifiers::COMMAND), None);
        assert_eq!(click(&mut app, 3, Modifiers::COMMAND), None);
    }

    #[test]
    fn split_divider_drags_within_limits_and_resets() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, true);
        let panes = |app: &mut App| {
            frame(app, &ctx, vec![]);
            let output = frame(app, &ctx, vec![]);
            let x = |label| label_position(&output, label).unwrap().x;
            (x("DOCUMENT"), x("MARKDOWN PREVIEW"))
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // Skip the sidebar's own resize line, at 224.
        let divider = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::LineSegment { points, .. }
                        if points[0].x == points[1].x
                            && points[0].x > 300.0
                            && (points[1].y - points[0].y).abs() > 400.0 =>
                    {
                        Some(egui::pos2(points[0].x, 400.0))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let drag = |app: &mut App, dx: f32| {
            let from = divider(&frame(app, &ctx, vec![]));
            let to = from + Vec2::new(dx, 0.0);
            frame(app, &ctx, vec![egui::Event::PointerMoved(from)]);
            frame(app, &ctx, vec![button(from, true)]);
            frame(app, &ctx, vec![egui::Event::PointerMoved(to)]);
            frame(app, &ctx, vec![button(to, false)]);
        };
        let start = panes(&mut app);
        drag(&mut app, 120.0);
        let moved = panes(&mut app);
        assert_eq!(moved.0, start.0);
        assert!((moved.1 - start.1 - 120.0).abs() < 2.0);
        // Dragging far past either edge leaves both panes usable.
        drag(&mut app, 5000.0);
        let right = divider(&frame(&mut app, &ctx, vec![])).x;
        assert!((150.0..200.0).contains(&(1100.0 - right)));
        drag(&mut app, -5000.0);
        let narrow = panes(&mut app);
        assert!(narrow.1 - narrow.0 > 150.0);
        assert!(app.split > 0.0 && app.split < 0.5);
        // Double-click returns to an even split. Let earlier clicks expire first.
        for _ in 0..60 {
            frame(&mut app, &ctx, vec![]);
        }
        let pos = divider(&frame(&mut app, &ctx, vec![]));
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos)]);
        for _ in 0..2 {
            frame(&mut app, &ctx, vec![button(pos, true)]);
            frame(&mut app, &ctx, vec![button(pos, false)]);
        }
        assert_eq!(app.split, 0.5);
        assert!((panes(&mut app).1 - start.1).abs() < 1.0);
    }

    #[test]
    fn soft_wrap_off_keeps_lines_whole_and_scrolls_sideways() {
        for (view, find, line_numbers) in [
            (View::Editor, false, true),
            (View::Split, true, true),
            (View::Editor, false, false),
        ] {
            let ctx = egui::Context::default();
            let mut app = App::new(None, 72, false, false);
            app.document.view = view;
            app.line_numbers = line_numbers;
            app.document.text = format!("first{}\nsecond", " word".repeat(400));
            app.find_open = find;
            app.query = "word".into();
            app.refresh();
            // Position, clip and layout of the editor's text.
            let editor = |output: &egui::FullOutput| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if t.galley.text().ends_with("second")
                                && t.galley.job.sections[0].format.font_id
                                    == FontId::monospace(16.0) =>
                        {
                            Some((t.pos, s.clip_rect, t.galley.clone()))
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let go_to = |app: &mut App, at: usize| {
                app.document.pending_selection = Some(at..at);
                for _ in 0..60 {
                    frame(app, &ctx, vec![]);
                }
                editor(&frame(app, &ctx, vec![]))
            };
            let wrapped = go_to(&mut app, 0);
            assert!(wrapped.2.rows.len() > 2);
            app.wrap = false;
            let (start, clip, galley) = go_to(&mut app, 0);
            assert_eq!(galley.rows.len(), 2);
            assert!(start.x >= clip.left());
            // The end of the long line scrolls into view, inside the text pane.
            let end = app.document.text.find('\n').unwrap();
            let (scrolled, clip, galley) = go_to(&mut app, end);
            assert!(scrolled.x < start.x - 1000.0);
            let caret = scrolled.x + galley.rows[0].size.x;
            assert!(clip.left() < caret && caret <= clip.right());
            // Line numbers have their own space, so text never runs under them.
            let (back, clip, _) = go_to(&mut app, 0);
            assert!((back.x - start.x).abs() < 1.0 && back.x >= clip.left());
            // An empty document still accepts typing.
            app.find_open = false;
            app.document.text.clear();
            app.refresh();
            app.document.pending_selection = Some(0..0);
            app.focus = true;
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![egui::Event::Text("typed".into())]);
            assert_eq!(app.document.text, "typed");
        }
    }

    #[test]
    fn cheatsheet_renders_examples_and_copies_them() {
        fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t) => {
                    out.push((t.galley.text().to_owned(), t.visual_bounding_rect()))
                }
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        click_label(&mut app, &ctx, "Help");
        click_label(&mut app, &ctx, "Markdown Cheatsheet");
        for _ in 0..15 {
            frame(&mut app, &ctx, vec![]);
        }
        let output = frame(&mut app, &ctx, vec![]);
        let mut found = Vec::new();
        for shape in &output.shapes {
            texts(&shape.shape, &mut found);
        }
        // egui paints a warning over widgets whose ids collide.
        assert!(!found.iter().any(|(text, _)| text.contains("use of")));
        let rect = |label: &str| {
            found
                .iter()
                .find(|(text, _)| text.trim() == label)
                .unwrap_or_else(|| panic!("Missing: {label} in {found:?}"))
                .1
        };
        for (source, rendered) in [("**bold**", "bold"), ("*italic*", "italic")] {
            assert!(rect(rendered).left() > rect(source).right());
            assert!((rect(rendered).center().y - rect(source).center().y).abs() < 20.0);
        }
        let pos = rect("**bold**").center();
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(pos), event(true)],
        );
        let output = frame(&mut app, &ctx, vec![event(false)]);
        assert!(
            output
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(text) if text == "**bold**"))
        );
        // The editor is ready for the paste while the cheatsheet stays open.
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Paste("**bold**".into())]);
        assert_eq!(app.document.text, "**bold**");
        assert!(app.cheatsheet);
        // Every example renders without id collisions, including those below the fold.
        let mut cache = markdown::Cache::default();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(900.0, 3000.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    markdown::cheatsheet(ui, &mut cache);
                });
            },
        );
        found.clear();
        for shape in &output.shapes {
            texts(&shape.shape, &mut found);
        }
        assert!(!found.iter().any(|(text, _)| text.contains("use of")));
        for (name, source) in markdown::EXAMPLES {
            for text in [name, source] {
                assert!(found.iter().any(|(t, _)| t == text), "Missing: {text}");
            }
        }
        for text in ["Subsection", "Nested", "let answer = 42;", "Pears", "Below"] {
            assert!(
                found.iter().any(|(t, _)| t.trim() == text),
                "Missing: {text}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn spelling_marks_show_in_prose_but_not_in_code() {
        for (name, text, marked) in [
            ("notes.txt", "wrod", true),
            ("notes.md", "wrod", true),
            ("README", "wrod", true),
            ("server.log", "wrod", true),
            ("job.PY", "wrod", false),
            ("table.csv", "wrod", false),
            ("Makefile", "wrod", false),
            ("run", "#!/bin/sh\nwrod", false),
        ] {
            let ctx = egui::Context::default();
            let mut app = App::new(None, 72, false, false);
            app.load(PathBuf::from("/txt-missing").join(name));
            app.document.view = View::Editor;
            app.document.text = text.into();
            // Supply the result directly, after the pause that precedes a check.
            std::thread::sleep(std::time::Duration::from_millis(360));
            frame(&mut app, &ctx, vec![]);
            let start = text.find("wrod").unwrap();
            app.spelling.mark_for_test(start..start + 4);
            let output = frame(&mut app, &ctx, vec![]);
            let dots = output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Circle(c)
                    if c.fill == Color32::from_rgb(240, 65, 65))
            });
            assert_eq!(dots, marked, "{name}");
        }
        assert!(is_prose(None, "An untitled document"));
    }

    #[test]
    fn expanded_recent_files_keep_their_heading_in_view() {
        for count in [2, 10] {
            let ctx = egui::Context::default();
            let mut app = App::new(None, 72, false, false);
            for index in (0..count).rev() {
                app.recent
                    .record(PathBuf::from(format!("/txt-missing/r{index}.txt")));
            }
            click_label(&mut app, &ctx, "RECENT FILES");
            for _ in 0..30 {
                frame(&mut app, &ctx, vec![]);
            }
            let output = frame(&mut app, &ctx, vec![]);
            let visible = |label: &str| {
                output.shapes.iter().any(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        t.galley.text() == label
                            && s.clip_rect.contains_rect(t.visual_bounding_rect())
                    }
                    _ => false,
                })
            };
            assert!(visible("OPEN FILES") && visible("RECENT FILES"));
            assert!(visible("r0.txt") && visible("r1.txt"), "{count} files");
        }
    }

    #[test]
    fn wrap_guide_marks_the_wrap_position_only_when_wrapping() {
        for view in [View::Editor, View::Split] {
            let ctx = egui::Context::default();
            let mut app = App::new(None, 30, false, false);
            app.document.view = view;
            app.document.text = "x".repeat(200);
            app.refresh();
            // Short vertical dashes, all at one position.
            let guide = |output: &egui::FullOutput| {
                let mut found: Vec<f32> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::LineSegment { points: [a, b], .. }
                            if a.x == b.x && (b.y - a.y).abs() <= 2.5 =>
                        {
                            Some(a.x)
                        }
                        _ => None,
                    })
                    .collect();
                found.dedup();
                found
            };
            frame(&mut app, &ctx, vec![]);
            let output = frame(&mut app, &ctx, vec![]);
            let text_right = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().len() == 200 => {
                        assert_eq!(t.galley.rows[0].glyphs.len(), 30);
                        Some(t.pos.x + t.galley.rows[0].size.x)
                    }
                    _ => None,
                })
                .unwrap();
            let x = guide(&output);
            assert_eq!(x.len(), 1);
            assert!((0.0..3.0).contains(&(x[0] - text_right)));
            app.wrap = false;
            assert!(guide(&frame(&mut app, &ctx, vec![])).is_empty());
        }
    }

    #[test]
    fn recent_files_can_be_removed_or_cleared() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        let path = |name: &str| PathBuf::from("/txt-missing").join(name);
        for name in ["c.txt", "b.txt", "a.txt"] {
            app.recent.record(path(name));
        }
        let settle = |app: &mut App| {
            for _ in 0..15 {
                frame(app, &ctx, vec![]);
            }
        };
        click_label(&mut app, &ctx, "RECENT FILES");
        settle(&mut app);
        // The × sits at the right edge of the row.
        let output = frame(&mut app, &ctx, vec![]);
        let row = label_position(&output, "a.txt").unwrap();
        let right = egui::panel::PanelState::load(&ctx, Id::new("files-sidebar"))
            .unwrap()
            .rect
            .right();
        let pos = egui::pos2(right - 8.0 - 14.0, row.y);
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(pos), event(true)],
        );
        frame(&mut app, &ctx, vec![event(false)]);
        assert_eq!(app.recent.paths, vec![path("b.txt"), path("c.txt")]);
        // Removing must not also try to open the (missing) file.
        assert!(app.error.is_none());
        settle(&mut app);
        click_label_with(&mut app, &ctx, "b.txt", egui::PointerButton::Secondary);
        click_label(&mut app, &ctx, "Remove from Recent Files");
        assert_eq!(app.recent.paths, vec![path("c.txt")]);
        settle(&mut app);
        click_label_with(&mut app, &ctx, "c.txt", egui::PointerButton::Secondary);
        click_label(&mut app, &ctx, "Clear Recent Files");
        assert!(app.recent.paths.is_empty());
        let output = frame(&mut app, &ctx, vec![]);
        assert!(label_position(&output, "RECENT FILES").is_none());
        assert!(app.error.is_none());
    }

    fn click_label(app: &mut App, ctx: &egui::Context, label: &str) {
        click_label_with(app, ctx, label, egui::PointerButton::Primary);
    }
    fn click_label_with(
        app: &mut App,
        ctx: &egui::Context,
        label: &str,
        button: egui::PointerButton,
    ) {
        frame(app, ctx, vec![]);
        let output = frame(app, ctx, vec![]);
        let pos =
            label_position(&output, label).unwrap_or_else(|| panic!("Missing button: {label}"));
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(app, ctx, vec![egui::Event::PointerMoved(pos), event(true)]);
        frame(app, ctx, vec![event(false)]);
    }
    #[test]
    fn sidebar_rename_keeps_edits_and_extension() {
        let dir = std::env::temp_dir().join(format!("txt-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let old = dir.join("café.txt");
        let new = dir.join("notes.txt");
        std::fs::write(&old, "original").unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(Some(old.clone()), 72, false, false);
        app.document.text = "edited".into();
        app.changed();
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        click_label(&mut app, &ctx, "café.txt");
        click_label(&mut app, &ctx, "café.txt");
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Text("notes".into())]);
        assert_eq!(app.rename.as_ref().unwrap().name, "notes.txt");
        frame(&mut app, &ctx, vec![key(Key::Enter)]);
        assert!(app.rename.is_none());
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "original");
        assert_eq!(app.recent.paths, vec![new.clone()]);
        assert!(app.document.dirty);
        assert!(app.save(false));
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "edited");
        click_label_with(&mut app, &ctx, "notes.txt", egui::PointerButton::Secondary);
        click_label(&mut app, &ctx, "Rename…");
        frame(&mut app, &ctx, vec![]);
        assert!(app.rename.is_some());
        frame(&mut app, &ctx, vec![key(Key::Escape)]);
        assert!(app.rename.is_none());
        std::fs::remove_file(new).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn sidebar_duplicate_copies_edits_and_leaves_the_original_alone() {
        let dir = std::env::temp_dir().join(format!("txt-sidebar-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let source = dir.join("notes.md");
        std::fs::write(&source, "original").unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(Some(source.clone()), 72, false, false);
        let id = app.document.id;
        app.document.text = "edited".into();
        app.changed();
        click_label_with(&mut app, &ctx, "notes.md", egui::PointerButton::Secondary);
        click_label(&mut app, &ctx, "Duplicate");
        assert!(app.error.is_none());
        let copy = dir.join("notes copy.md");
        assert_eq!(app.document.name(), "notes copy.md");
        assert_eq!(app.document.view, View::Split);
        assert_eq!(app.document.text, "edited");
        assert!(!app.document.dirty);
        assert_eq!(app.recent.paths[0], copy);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "edited");
        assert_eq!(std::fs::read_to_string(&source).unwrap(), "original");
        // The copy saves to its own file; the original keeps its unsaved edits.
        app.document.text = "copy only".into();
        app.changed();
        assert!(app.save(false));
        app.switch_document(id);
        assert!(app.document.dirty);
        assert_eq!(app.document.text, "edited");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "copy only");
        assert_eq!(std::fs::read_to_string(&source).unwrap(), "original");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_view_browses_and_opens_files() {
        let dir = std::env::temp_dir().join(format!("txt-browse-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("outer/inner")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let root = dir.join("outer");
        std::fs::write(root.join("inner/deep.txt"), "deep").unwrap();
        std::fs::write(root.join("top.txt"), "top").unwrap();
        std::fs::write(root.join("photo.png"), "x").unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.browser.active = true;
        app.browser.go_to(root.clone());
        // Folders load on another thread; also lets a double-click expire.
        let wait = |app: &mut App, label: &str, present: bool| {
            for _ in 0..30 {
                frame(app, &ctx, vec![]);
            }
            for _ in 0..500 {
                if label_position(&frame(app, &ctx, vec![]), label).is_some() == present {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("{label} present: expected {present}");
        };
        wait(&mut app, "top.txt", true);
        let output = frame(&mut app, &ctx, vec![]);
        let y = |label| label_position(&output, label).unwrap().y;
        assert!(y("OPEN FILES") < y("outer") && y("outer") < y("inner"));
        assert!(y("inner") < y("photo.png") && y("photo.png") < y("top.txt"));
        // One click on a file only selects it.
        click_label(&mut app, &ctx, "top.txt");
        assert!(app.document.file.is_none());
        wait(&mut app, "top.txt", true);
        // The arrow beside the title hides the files, and shows them again.
        let toggle = |app: &mut App| {
            frame(app, &ctx, vec![]);
            let output = frame(app, &ctx, vec![]);
            let title = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "outer" => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap();
            let pos = egui::pos2(title.left() - 30.0, title.center().y);
            let event = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(app, &ctx, vec![egui::Event::PointerMoved(pos), event(true)]);
            frame(app, &ctx, vec![event(false)]);
        };
        toggle(&mut app);
        assert!(app.browser.collapsed);
        wait(&mut app, "top.txt", false);
        toggle(&mut app);
        assert!(!app.browser.collapsed);
        wait(&mut app, "top.txt", true);
        // One click expands a folder, and another closes it.
        click_label(&mut app, &ctx, "inner");
        wait(&mut app, "deep.txt", true);
        click_label(&mut app, &ctx, "inner");
        wait(&mut app, "deep.txt", false);
        // A double-click goes inside, where a double-click opens the file.
        click_label(&mut app, &ctx, "inner");
        click_label(&mut app, &ctx, "inner");
        wait(&mut app, "top.txt", false);
        wait(&mut app, "deep.txt", true);
        click_label(&mut app, &ctx, "deep.txt");
        click_label(&mut app, &ctx, "deep.txt");
        assert_eq!(app.document.text, "deep");
        // The title's menu leads back to the enclosing folder.
        wait(&mut app, "deep.txt", true);
        click_label(&mut app, &ctx, "inner");
        click_label(&mut app, &ctx, "outer");
        wait(&mut app, "top.txt", true);
        // Images are not opened.
        click_label(&mut app, &ctx, "photo.png");
        click_label(&mut app, &ctx, "photo.png");
        assert_eq!(app.document.text, "deep");
        assert!(app.error.is_none());
        // New files appear when the window regains focus.
        std::fs::write(root.join("later.txt"), "").unwrap();
        let _ = ctx.run(
            egui::RawInput {
                focused: false,
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        wait(&mut app, "later.txt", true);
        // A file deleted elsewhere is reported, not opened as a blank document.
        std::fs::remove_file(root.join("top.txt")).unwrap();
        click_label(&mut app, &ctx, "top.txt");
        click_label(&mut app, &ctx, "top.txt");
        assert!(app.error.take().unwrap().contains("no longer available"));
        wait(&mut app, "top.txt", false);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn display_path_shortens_home_and_keeps_filename() {
        let home = Some(Path::new("/Users/me"));
        assert_eq!(
            display_path(Path::new("/Users/me/a/b.txt"), home),
            "~/a/b.txt"
        );
        assert_eq!(
            display_path(Path::new("/Users/meg/b.txt"), home),
            "/Users/meg/b.txt"
        );
        assert_eq!(display_path(Path::new("/tmp/b.txt"), None), "/tmp/b.txt");
        let fit = |n| move |s: &str| s.chars().count() <= n;
        assert_eq!(elide_start("~/é/b.txt", fit(9)).unwrap(), "~/é/b.txt");
        assert_eq!(elide_start("~/café/b.txt", fit(8)).unwrap(), "…é/b.txt");
        assert_eq!(elide_start("~/b.txt", fit(0)), None);
    }

    #[test]
    fn status_bar_path_copies_full_path() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.load(PathBuf::from("/txt-missing/notes.txt"));
        let label = "/txt-missing/notes.txt";
        click_label_with(&mut app, &ctx, label, egui::PointerButton::Secondary);
        click_label(&mut app, &ctx, "Copy Path");
        assert_eq!(app.message, "Path copied");
        app.message.clear();
        for _ in 0..15 {
            frame(&mut app, &ctx, vec![]);
        }
        let pos = label_position(&frame(&mut app, &ctx, vec![]), label).unwrap();
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(pos), event(true)],
        );
        let output = frame(&mut app, &ctx, vec![event(false)]);
        assert!(
            output
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(text) if text == label))
        );
        assert_eq!(app.message, "Path copied");
    }

    #[test]
    fn find_highlights_matches_in_both_themes() {
        for (appearance, dark) in [(Appearance::Light, false), (Appearance::Dark, true)] {
            let ctx = egui::Context::default();
            let mut app = App::new(None, 72, false, false);
            app.appearance = appearance;
            app.document.text = "He has erected a multitude of New Offices, and sent hither swarms of Officers.\nCafé HITHER".into();
            app.refresh();
            app.query = "hither".into();
            app.find_open = true;
            let palette = Palette::new(dark);
            let highlighted = |output: egui::FullOutput| {
                let text = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text().starts_with("He has erected") => {
                            Some(t)
                        }
                        _ => None,
                    })
                    .unwrap();
                let job = &text.galley.job;
                job.sections
                    .iter()
                    .filter(|s| s.format.background == palette.find_match)
                    .map(|s| job.text[s.byte_range.clone()].to_owned())
                    .collect::<Vec<_>>()
            };
            frame(&mut app, &ctx, vec![]);
            assert_eq!(
                highlighted(frame(&mut app, &ctx, vec![])),
                ["hither", "HITHER"]
            );
            app.case_sensitive = true;
            app.search_dirty = true;
            assert_eq!(highlighted(frame(&mut app, &ctx, vec![])), ["hither"]);
            assert!(label_position(&frame(&mut app, &ctx, vec![]), "1 match").is_some());
            app.find_next(false);
            frame(&mut app, &ctx, vec![]);
            let output = frame(&mut app, &ctx, vec![]);
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.rows.iter().any(|row|
                    row.visuals.mesh.vertices.iter().any(|v| v.color == palette.selected_match)))));
            app.find_open = false;
            assert!(highlighted(frame(&mut app, &ctx, vec![])).is_empty());
            assert!(!app.document.dirty);
        }
    }

    #[test]
    fn shortcuts_reveal_controls_and_search_keeps_focus() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        let command = |key, shift| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                command: true,
                mac_cmd: cfg!(target_os = "macos"),
                ctrl: !cfg!(target_os = "macos"),
                shift,
                ..Default::default()
            },
        };
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![command(Key::B, true)]);
        assert!(!app.sidebar_visible);
        frame(&mut app, &ctx, vec![command(Key::Comma, false)]);
        assert!(app.text_options_open);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!app.text_options_open);
        frame(&mut app, &ctx, vec![command(Key::F, false)]);
        frame(&mut app, &ctx, vec![egui::Event::Text("needle".into())]);
        assert_eq!(app.query, "needle");
        assert!(app.document.text.is_empty());
        assert!(!app.show_replace);
        click_label(&mut app, &ctx, "Replace");
        assert!(app.show_replace);
    }
    #[test]
    fn cycling_and_escape_from_unsaved_dialog_preserve_documents() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.document.text = "Keep this".into();
        app.changed();
        let first = app.document.id;
        app.perform(Action::New, &ctx);
        let second = app.document.id;
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::CTRL,
            }],
        );
        assert_eq!(app.document.id, first);
        app.cycle_document(true);
        assert_eq!(app.document.id, second);
        app.switch_document(first);
        app.request(Action::Close, &ctx);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(app.pending.is_none());
        assert_eq!(app.document.text, "Keep this");
        assert!(app.document.dirty);
    }
    #[test]
    fn sidebar_switches_documents_and_preserves_independent_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Text("first edits".into())],
        );
        let first = app.document.id;
        app.request(Action::New, &ctx);
        assert!(app.pending.is_none());
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Text("second edits".into())],
        );
        let second = app.document.id;
        click_label(&mut app, &ctx, &format!("Untitled {first}"));
        assert_eq!(app.document.id, first);
        assert_eq!(app.document.text, "first edits");
        assert!(app.document.dirty);
        let undo = egui::Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                command: true,
                mac_cmd: cfg!(target_os = "macos"),
                ctrl: !cfg!(target_os = "macos"),
                ..Default::default()
            },
        };
        frame(&mut app, &ctx, vec![undo]);
        assert!(app.document.text.is_empty());
        click_label(&mut app, &ctx, &format!("Untitled {second}"));
        assert_eq!(app.document.text, "second edits");
        assert!(app.document.dirty);
    }
    #[test]
    fn quit_checks_every_dirty_file_and_cancel_preserves_edits() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.document.text = "first".into();
        app.changed();
        app.request(Action::New, &ctx);
        app.document.text = "second".into();
        app.changed();
        let second = app.document.id;
        app.request(Action::Quit, &ctx);
        assert!(matches!(app.pending, Some(Action::Quit)));
        click_label(&mut app, &ctx, "Don't Save");
        assert_ne!(app.document.id, second);
        assert!(matches!(app.pending, Some(Action::Quit)));
        click_label(&mut app, &ctx, "Cancel");
        assert!(app.pending.is_none());
        assert!(!app.closing);
        assert!(app.quit_discarded.is_empty());
        assert!(app.document.dirty && app.other_documents[0].dirty);
        app.request(Action::Quit, &ctx);
        click_label(&mut app, &ctx, "Don't Save");
        click_label(&mut app, &ctx, "Don't Save");
        assert!(app.closing);
    }
    #[test]
    fn dock_icon_uses_txt_artwork() {
        let options = native_options();
        let icon = options.viewport.icon.unwrap();
        assert_eq!((icon.width, icon.height), (512, 512));
        assert_eq!(icon.rgba[3], 0);
        let pixel = &icon.rgba[4 * (100 * 512 + 256)..];
        assert!(pixel[2] > pixel[0] && pixel[3] == 255);
    }
    #[test]
    fn preview_follows_document() {
        let mut app = App::new(None, 72, false, false);
        app.load("example.MD".into());
        assert_eq!(app.document.view, View::Split);
        let id = app.document.id;
        app.load("example.txt".into());
        assert_eq!(app.document.view, View::Editor);
        app.switch_document(id);
        assert_eq!(app.document.view, View::Split);
        app.document.view = View::Editor;
        app.load("other.markdown".into());
        assert_eq!(app.document.view, View::Split);
        app.switch_document(id);
        assert_eq!(app.document.view, View::Editor);
    }
    #[test]
    fn preview_only_hides_source_until_it_is_needed() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, true);
        let long = "word ".repeat(200);
        let cell = "x".repeat(300);
        app.document.text =
            format!("# Title\n\n{long}\n\n| A | B |\n|---|---|\n| {cell} | end |\n\n{long}\n");
        app.refresh();
        let source = app.document.text.clone();
        click_label(&mut app, &ctx, "Preview");
        assert_eq!(app.document.view, View::Preview);
        frame(&mut app, &ctx, vec![]);
        // Typing and undo must not reach the hidden source.
        let output = frame(&mut app, &ctx, vec![egui::Event::Text("typed".into())]);
        assert_eq!(app.document.text, source);
        assert!(label_position(&output, "DOCUMENT").is_none());
        assert!(label_position(&output, "MARKDOWN PREVIEW").is_some());
        assert!(label_position(&output, "Title").is_some());
        let widths: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("word word") => {
                    Some(t.galley.size().x)
                }
                _ => None,
            })
            .collect();
        assert!(widths[0] <= markdown::reading_width(app.font_size));
        // Find needs the source, so it returns to Split with the match selected.
        app.query = "Title".into();
        app.search_dirty = true;
        app.find_next(false);
        assert_eq!(app.document.view, View::Split);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(&app.document.text[app.document.selection.clone()], "Title");
        let press = || egui::Event::Key {
            key: Key::P,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        let command_p = |app: &mut App| {
            let _ = ctx.run(
                egui::RawInput {
                    modifiers: Modifiers::COMMAND,
                    events: vec![press()],
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            );
            app.document.view
        };
        assert_eq!(command_p(&mut app), View::Preview);
        assert_eq!(command_p(&mut app), View::Editor);
        assert_eq!(command_p(&mut app), View::Split);
        // Returning from Preview restores typing.
        app.set_view(View::Preview);
        frame(&mut app, &ctx, vec![]);
        app.set_view(View::Editor);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Text("Typed".into())]);
        assert!(app.document.text.contains("Typed"));
    }
    #[test]
    fn files_reopen_without_duplicates_and_save_independently() {
        let dir = std::env::temp_dir().join(format!("txt-documents-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("first.txt");
        let second = dir.join("second.txt");
        std::fs::write(&first, "original first").unwrap();
        std::fs::write(&second, "original second").unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(Some(first.clone()), 72, false, false);
        app.document.text = "changed first".into();
        app.changed();
        let first_id = app.document.id;
        app.load(second.clone());
        app.document.text = "changed second".into();
        app.changed();
        app.load(dir.join(".").join("first.txt"));
        assert_eq!(app.document.id, first_id);
        assert_eq!(app.other_documents.len(), 1);
        assert_eq!(app.document.text, "changed first");
        assert!(app.save(false));
        assert!(!app.document.dirty);
        assert!(app.other_documents[0].dirty);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "changed first");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "original second");
        app.request(Action::Close, &ctx);
        assert_eq!(app.document.text, "changed second");
        app.request(Action::Close, &ctx);
        assert!(app.pending.is_some());
        click_label(&mut app, &ctx, "Cancel");
        assert_eq!(app.document.text, "changed second");
        app.request(Action::Close, &ctx);
        click_label(&mut app, &ctx, "Save");
        assert!(app.document.file.is_none());
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "changed second");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn ten_recent_files_survive_storage_round_trip_and_window_persistence_is_enabled() {
        #[derive(Default)]
        struct Storage(std::collections::HashMap<String, String>);
        impl eframe::Storage for Storage {
            fn get_string(&self, key: &str) -> Option<String> {
                self.0.get(key).cloned()
            }
            fn set_string(&mut self, key: &str, value: String) {
                self.0.insert(key.into(), value);
            }
            fn flush(&mut self) {}
        }
        let mut app = App::new(None, 72, false, false);
        for index in 0..12 {
            app.recent
                .record(PathBuf::from(format!("/tmp/file-{index}.txt")));
        }
        app.recent.record(PathBuf::from("/tmp/file-5.txt"));
        assert_eq!(app.recent.paths.len(), 10);
        assert_eq!(app.recent.paths[0], PathBuf::from("/tmp/file-5.txt"));
        assert!(!app.recent.paths.contains(&PathBuf::from("/tmp/file-0.txt")));
        app.appearance = Appearance::Dark;
        app.sidebar_visible = false;
        app.wrap = false;
        assert!(app.line_numbers);
        app.line_numbers = false;
        app.split = 0.3;
        app.columns = 98;
        app.font_size = 19.0;
        let mut storage = Storage::default();
        eframe::App::save(&mut app, &mut storage);
        let mut restored = App::new(None, 72, false, false);
        restored.restore_recent(Some(&storage));
        assert_eq!(restored.recent.paths, app.recent.paths);
        assert!(restored.appearance == Appearance::Dark);
        assert!(!restored.sidebar_visible && !restored.wrap);
        assert!(!restored.line_numbers);
        assert_eq!(restored.split, 0.3);
        assert_eq!(restored.columns, 98);
        assert_eq!(restored.font_size, 19.0);
        // Settings saved before line numbers existed leave them on.
        storage
            .0
            .insert("display-preferences".into(), "(wrap:false)".into());
        let mut upgraded = App::new(None, 72, false, false);
        upgraded.restore_recent(Some(&storage));
        assert!(upgraded.line_numbers && !upgraded.wrap);
        assert_eq!(upgraded.split, 0.5);
        assert!(native_options().persist_window);
        assert!(!eframe::App::persist_egui_memory(&app));
    }
    #[test]
    fn desktop_edit_find_replace_and_preview() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, true);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Text("# Hello 世界\nA quiet editor.\n".into())],
        );
        assert_eq!(app.document.text, "# Hello 世界\nA quiet editor.\n");
        assert!(app.document.dirty);
        app.query = "世界".into();
        app.find_next(false);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(&app.document.text[app.document.selection.clone()], "世界");
        app.replacement = "Rust".into();
        app.replace(false, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(app.document.text.contains("Hello Rust"));
        app.document.view = View::Editor;
        app.columns = 20;
        frame(&mut app, &ctx, vec![]);
        app.document.view = View::Split;
        app.wrap = false;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.document.lines, 3);
    }
    #[test]
    fn preview_stays_beside_editor_and_stacks_document_blocks() {
        use egui::epaint::{Shape, TextShape};
        fn collect(shape: &Shape, texts: &mut Vec<TextShape>) {
            match shape {
                Shape::Text(text) => texts.push(text.clone()),
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, texts)),
                _ => {}
            }
        }
        // Exercise the actual app layout, including narrow panes, zoom and no-wrap mode.
        for (width, size, wrap, dark) in [(1100.0, 16.0, true, true), (700.0, 22.0, false, false)] {
            let ctx = egui::Context::default();
            let mut app = App::new(None, 72, false, true);
            app.document.text = "# Preview title\n\nA paragraph below the heading.\n\n```rust\nlet answer = 42;\n```\n\n| Name | Value |\n| --- | --- |\n| Result | Forty-two |\n\n- Parent\n  - Nested child\n".into();
            app.font_size = size;
            app.wrap = wrap;
            app.appearance = if dark {
                Appearance::Dark
            } else {
                Appearance::Light
            };
            app.refresh();
            let mut texts = Vec::new();
            for _ in 0..2 {
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(width, 1000.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.draw(ctx),
                );
                texts.clear();
                for shape in &output.shapes {
                    collect(&shape.shape, &mut texts);
                }
            }
            let find = |label: &str| {
                texts
                    .iter()
                    .find(|text| text.galley.text() == label)
                    .unwrap_or_else(|| panic!("Missing rendered text: {label}"))
            };
            let editor = find("DOCUMENT");
            let preview = find("MARKDOWN PREVIEW");
            assert!((editor.pos.y - preview.pos.y).abs() < 1.0);
            assert!((preview.pos.x - (width + editor.pos.x) * 0.5).abs() < 25.0);
            let title = find("Preview title");
            let paragraph = find("A paragraph below the heading.");
            let code = find("let answer = 42;");
            assert!(title.pos.y > preview.pos.y);
            assert!(paragraph.pos.y >= title.pos.y + title.galley.size().y);
            assert!(code.pos.y > paragraph.pos.y);
            for text in [
                title,
                paragraph,
                code,
                find("Forty-two"),
                find("Nested child"),
            ] {
                assert!(text.pos.x >= preview.pos.x);
                assert!(
                    text.pos.x + text.galley.size().x <= width,
                    "Text outside preview: {}",
                    text.galley.text()
                );
            }
            assert!(title.galley.size().y > paragraph.galley.rows[0].size.y);
            // Replacing the source must update the preview while retaining its cache.
            app.document.text = "# Updated document".into();
            app.refresh();
            let output = ctx.run(egui::RawInput::default(), |ctx| app.draw(ctx));
            texts.clear();
            for shape in &output.shapes {
                collect(&shape.shape, &mut texts);
            }
            assert!(
                texts
                    .iter()
                    .any(|text| text.galley.text() == "Updated document")
            );
            assert!(
                !texts
                    .iter()
                    .any(|text| text.galley.text() == "Preview title")
            );
        }
    }
    #[test]
    fn read_only_keeps_text_and_allows_selection() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, true, false);
        app.document.text = "Original".into();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Text("changed".into())]);
        assert_eq!(app.document.text, "Original");
        app.document.pending_selection = Some(0..8);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.document.selection, 0..8);
    }
    #[test]
    fn replace_all_unicode_offsets() {
        let mut app = App::new(None, 72, false, false);
        app.document.text = "世界 A a 世界".into();
        app.query = "a".into();
        app.replacement = "🦀".into();
        app.search_dirty = true;
        app.replace(true, &egui::Context::default());
        assert_eq!(app.document.text, "世界 🦀 🦀 世界");
    }
    #[test]
    fn dirty_document_requires_decision() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        app.document.text = "keep this".into();
        app.changed();
        app.request(Action::Close, &ctx);
        assert!(app.pending.is_some());
        assert_eq!(app.document.text, "keep this");
    }
    #[test]
    fn keyboard_undo_redo() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Text("hello".into())]);
        let key = |shift| egui::Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                command: true,
                mac_cmd: cfg!(target_os = "macos"),
                ctrl: !cfg!(target_os = "macos"),
                shift,
                ..Default::default()
            },
        };
        frame(&mut app, &ctx, vec![key(false)]);
        assert_eq!(app.document.text, "");
        frame(&mut app, &ctx, vec![key(true)]);
        assert_eq!(app.document.text, "hello");
    }
    #[test]
    fn wrap_is_seventy_two_columns() {
        let ctx = egui::Context::default();
        let mut text = "a".repeat(144);
        let mut lengths = Vec::new();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1200.0, 800.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let font = FontId::monospace(16.0);
                    let width = ui.fonts_mut(|f| f.glyph_width(&font, 'M')) * 72.0;
                    let output = TextEdit::multiline(&mut text)
                        .font(font)
                        .desired_width(width)
                        .show(ui);
                    lengths = output.galley.rows.iter().map(|r| r.glyphs.len()).collect();
                });
            },
        );
        assert_eq!(lengths, vec![72, 72]);
    }
    #[test]
    fn replace_all_has_its_own_undo_point() {
        let ctx = egui::Context::default();
        let mut app = App::new(None, 72, false, false);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Text("first first".into())],
        );
        app.query = "first".into();
        app.replacement = "second".into();
        app.replace(true, &ctx);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers {
                    command: true,
                    mac_cmd: cfg!(target_os = "macos"),
                    ctrl: !cfg!(target_os = "macos"),
                    ..Default::default()
                },
            }],
        );
        assert_eq!(app.document.text, "first first");
    }
}
