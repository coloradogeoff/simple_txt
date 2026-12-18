//! The sidebar's folder view. Folders are read on background threads, so a slow
//! or disconnected network drive never blocks the window.
use crate::design::{self, Icon, Palette};
use eframe::egui;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

const ROW_HEIGHT: f32 = 26.0;
/// Common formats that are never plain text. These are shown dimmed.
const NOT_TEXT: &str = " 7z a aac aiff app avi bin bmp bz2 class db dll dmg doc docx dylib exe \
    flac gif gz h5 heic icns ico iso jar jpeg jpg key m4a m4v mkv mov mp3 mp4 mpeg nc numbers o \
    ods odt otf pages parquet pdf pkg png ppt pptx psd pyc rar rlib so sqlite sqlite3 tar tgz tif \
    tiff ttf wav webm webp woff woff2 xls xlsx xz zip zst ";

pub enum Action {
    Open(PathBuf),
    CopyPath(PathBuf),
    #[cfg(target_os = "macos")]
    Reveal(PathBuf),
}

#[derive(Debug)]
struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
    text: bool,
}

type Contents = Result<Vec<Arc<Entry>>, String>;
type Loaded = (PathBuf, Contents);

#[derive(Default)]
struct Listing {
    contents: Option<Contents>,
    loading: bool,
    current: bool,
    requested: Option<Instant>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Saved {
    root: Option<PathBuf>,
    expanded: Vec<PathBuf>,
    collapsed: bool,
}

pub struct Browser {
    /// Off until the app starts for real, so tests do not read the home folder.
    pub active: bool,
    /// Whether only the title shows.
    pub collapsed: bool,
    root: Option<PathBuf>,
    expanded: BTreeSet<PathBuf>,
    selected: Option<PathBuf>,
    document: Option<PathBuf>,
    listings: HashMap<PathBuf, Listing>,
    window_focused: bool,
    results: (Sender<Loaded>, Receiver<Loaded>),
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            active: false,
            collapsed: false,
            root: None,
            expanded: BTreeSet::new(),
            selected: None,
            document: None,
            listings: HashMap::new(),
            window_focused: true,
            results: channel(),
        }
    }
}

impl Browser {
    pub fn restore(&mut self, saved: Saved) {
        self.root = saved.root;
        self.collapsed = saved.collapsed;
        self.expanded = saved.expanded.into_iter().collect();
    }

    pub fn saved(&self) -> Saved {
        let inside = |path: &&PathBuf| self.root.as_ref().is_some_and(|r| path.starts_with(r));
        Saved {
            root: self.root.clone(),
            collapsed: self.collapsed,
            expanded: self
                .expanded
                .iter()
                .filter(inside)
                .take(200)
                .cloned()
                .collect(),
        }
    }

    /// Rereads folders as they are shown, keeping the old contents meanwhile.
    pub fn refresh(&mut self) {
        for listing in self.listings.values_mut() {
            listing.current = false;
        }
    }

    pub fn go_to(&mut self, folder: PathBuf) {
        self.root = Some(folder);
        self.refresh();
    }

    fn go_up(&mut self) {
        let Some(old) = self.root.clone() else {
            return;
        };
        if let Some(parent) = old.parent() {
            self.go_to(parent.to_path_buf());
            // Show where we came from.
            self.selected = Some(old.clone());
            self.expanded.insert(old);
        }
    }

    fn request(&mut self, ctx: &egui::Context, folder: &Path) {
        let listing = self.listings.entry(folder.to_path_buf()).or_default();
        if listing.loading || listing.current {
            return;
        }
        listing.loading = true;
        listing.current = true;
        listing.requested = Some(Instant::now());
        let (folder, send, ctx) = (folder.to_path_buf(), self.results.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let contents = list(&folder);
            let _ = send.send((folder, contents));
            ctx.request_repaint();
        });
    }

    /// Adds the rows below `folder`, reading folders that are needed.
    fn rows(&mut self, ctx: &egui::Context, folder: &Path, depth: usize, out: &mut Vec<Row>) {
        self.request(ctx, folder);
        let listing = &self.listings[folder];
        let entries = match &listing.contents {
            None => {
                // Most folders load at once, so only mention it when one is slow.
                let delay = Duration::from_millis(300);
                let slow = listing.requested.is_some_and(|t| t.elapsed() >= delay);
                if !slow {
                    ctx.request_repaint_after(delay);
                }
                let note = if slow { "Loading…" } else { "" };
                return out.push(Row::Note(depth, note.into()));
            }
            Some(Err(error)) => return out.push(Row::Note(depth, error.clone())),
            Some(Ok(entries)) if entries.is_empty() => {
                return out.push(Row::Note(depth, "Empty folder".into()));
            }
            Some(Ok(entries)) => entries.clone(),
        };
        for entry in entries {
            let open = entry.folder && self.expanded.contains(&entry.path);
            out.push(Row::Entry(depth, open, entry.clone()));
            if open {
                self.rows(ctx, &entry.path, depth + 1, out);
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        palette: Palette,
        document: Option<&Path>,
    ) -> Option<Action> {
        while let Ok((folder, contents)) = self.results.1.try_recv() {
            let listing = self.listings.entry(folder).or_default();
            listing.contents = Some(contents);
            listing.loading = false;
        }
        // Files may have changed while another app was in front.
        let focused = ui.input(|i| i.focused);
        if focused && !self.window_focused {
            self.refresh();
        }
        self.window_focused = focused;
        if self.document.as_deref() != document {
            self.document = document.map(Path::to_path_buf);
            self.selected.clone_from(&self.document);
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let root = self
            .root
            .get_or_insert_with(|| {
                document
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    .or_else(|| home.clone())
                    .unwrap_or_else(|| "/".into())
            })
            .clone();
        self.header(ui, palette, &root, home.as_deref());
        if self.collapsed {
            return None;
        }
        // The header may have moved to another folder.
        let root = self.root.clone().unwrap_or(root);
        let mut rows = Vec::new();
        self.rows(ui.ctx(), &root, 0, &mut rows);

        let mut action = None;
        let mut enter = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt(("folder-view", &root))
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let (depth, open, entry) = match row {
                        Row::Note(depth, text) => {
                            design::tree_note(ui, text, *depth, ROW_HEIGHT, palette);
                            continue;
                        }
                        Row::Entry(depth, open, entry) => (*depth, *open, entry),
                    };
                    let usable = entry.folder || entry.text;
                    let response = design::tree_row(
                        ui,
                        egui::Id::new(("folder-view-row", &entry.path)),
                        &entry.name,
                        depth,
                        ROW_HEIGHT,
                        entry.folder.then_some(open),
                        self.selected.as_ref() == Some(&entry.path),
                        usable,
                        palette,
                    );
                    let mut opened = response.double_clicked();
                    if response.clicked() || response.secondary_clicked() {
                        self.selected = Some(entry.path.clone());
                    }
                    if response.clicked() && !opened && entry.folder {
                        if !self.expanded.remove(&entry.path) {
                            self.expanded.insert(entry.path.clone());
                            if let Some(listing) = self.listings.get_mut(&entry.path) {
                                listing.current = false;
                            }
                        }
                        ui.ctx().request_repaint();
                    }
                    response.context_menu(|ui| {
                        if ui.add_enabled(usable, egui::Button::new("Open")).clicked() {
                            opened = true;
                            ui.close();
                        }
                        #[cfg(target_os = "macos")]
                        if ui.button("Reveal in Finder").clicked() {
                            action = Some(Action::Reveal(entry.path.clone()));
                            ui.close();
                        }
                        if ui.button("Copy Path").clicked() {
                            action = Some(Action::CopyPath(entry.path.clone()));
                            ui.close();
                        }
                    });
                    if opened && entry.folder {
                        enter = Some(entry.path.clone());
                    } else if opened && entry.text {
                        action = Some(Action::Open(entry.path.clone()));
                    }
                    response.on_hover_text(if usable {
                        entry.path.display().to_string()
                    } else {
                        "txt can't open this kind of file".into()
                    });
                }
            });
        if let Some(folder) = enter {
            self.go_to(folder);
            ui.ctx().request_repaint();
        }
        action
    }

    /// The current folder's name, with a menu of places to go, and an up button.
    fn header(&mut self, ui: &mut egui::Ui, palette: Palette, root: &Path, home: Option<&Path>) {
        let mut target = None;
        let mut up = false;
        let mut choose = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if design::disclosure(ui, !self.collapsed, palette).clicked() {
                self.collapsed = !self.collapsed;
                self.refresh();
                ui.ctx().request_repaint();
            }
            let width = ui.available_width() - 28.0;
            let response = design::folder_title(ui, &folder_name(root), width, palette);
            egui::Popup::menu(&response).show(|ui| {
                for folder in root.ancestors().skip(1) {
                    if ui.button(folder_name(folder)).clicked() {
                        target = Some(folder.to_path_buf());
                    }
                }
                if root.parent().is_some() {
                    ui.separator();
                }
                if let Some(home) = home
                    && ui.button("Home").clicked()
                {
                    target = Some(home.to_path_buf());
                }
                let current = self.document.as_deref().and_then(Path::parent);
                if ui
                    .add_enabled(
                        current.is_some(),
                        egui::Button::new("Current File's Folder"),
                    )
                    .clicked()
                {
                    target = current.map(Path::to_path_buf);
                    self.selected.clone_from(&self.document);
                }
                choose = ui.button("Choose Folder…").clicked();
            });
            response.on_hover_text(root.display().to_string());
            ui.add_enabled_ui(root.parent().is_some(), |ui| {
                up = design::icon_button(ui, Icon::Up, "Enclosing folder").clicked();
            });
        });
        if up {
            self.go_up();
            self.collapsed = false;
        }
        if choose {
            target = rfd::FileDialog::new().set_directory(root).pick_folder();
        }
        if let Some(folder) = target {
            self.go_to(folder);
            self.collapsed = false;
        }
    }
}

enum Row {
    /// Depth, whether an expanded folder, and the item.
    Entry(usize, bool, Arc<Entry>),
    Note(usize, String),
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Visible items, folders first, then by name without regard to case.
fn list(folder: &Path) -> Contents {
    let explain = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => "Folder not available".to_owned(),
        std::io::ErrorKind::PermissionDenied => "No permission to open".to_owned(),
        _ => format!("Could not open: {e}"),
    };
    let mut entries = Vec::new();
    for item in std::fs::read_dir(folder).map_err(explain)? {
        let item = item.map_err(explain)?;
        let name = item.file_name().to_string_lossy().into_owned();
        let Ok(kind) = item.file_type() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let (is_folder, is_file) = if kind.is_symlink() {
            match std::fs::metadata(&path) {
                Ok(m) => (m.is_dir(), m.is_file()),
                Err(_) => continue,
            }
        } else {
            (kind.is_dir(), kind.is_file())
        };
        if !(is_folder || is_file) || (is_folder && hidden(&item)) {
            continue;
        }
        let text = is_file
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_none_or(|e| !NOT_TEXT.contains(&format!(" {} ", e.to_ascii_lowercase())));
        entries.push(Arc::new(Entry {
            path,
            name,
            folder: is_folder,
            text,
        }));
    }
    entries.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase(), e.name.clone()));
    Ok(entries)
}

/// Folders that Finder hides without a leading dot, such as ~/Library.
fn hidden(item: &std::fs::DirEntry) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const UF_HIDDEN: u32 = 0x8000;
        item.metadata().is_ok_and(|m| m.st_flags() & UF_HIDDEN != 0)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = item;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_folder_and_what_was_expanded_in_it() {
        let mut browser = Browser::default();
        browser.go_to("/a/b".into());
        browser.expanded = ["/a/b/c", "/elsewhere"].map(PathBuf::from).into();
        browser.collapsed = true;
        let mut restored = Browser::default();
        restored.restore(browser.saved());
        assert!(restored.collapsed);
        assert_eq!(restored.root, Some("/a/b".into()));
        assert_eq!(restored.expanded, ["/a/b/c"].map(PathBuf::from).into());
        // Going up shows the folder just left, still expanded.
        restored.go_up();
        assert_eq!(restored.root, Some("/a".into()));
        assert_eq!(restored.selected, Some("/a/b".into()));
        assert!(restored.expanded.contains(Path::new("/a/b")));
    }

    #[test]
    fn lists_folders_first_and_dims_files_that_are_not_text() {
        let dir = std::env::temp_dir().join(format!("txt-list-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("zoo")).unwrap();
        std::fs::create_dir_all(dir.join("Alpha")).unwrap();
        for name in ["b.txt", "A.md", "photo.PNG", ".hidden", "Makefile"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let entries = list(&dir).unwrap();
        let found: Vec<_> = entries.iter().map(|e| (e.name.as_str(), e.text)).collect();
        assert_eq!(
            found,
            [
                ("Alpha", false),
                ("zoo", false),
                ("A.md", true),
                ("b.txt", true),
                ("Makefile", true),
                ("photo.PNG", false),
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(list(&dir).unwrap_err(), "Folder not available");
    }
}
