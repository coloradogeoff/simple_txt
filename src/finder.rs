use eframe::egui::Context;
use std::{
    ffi::{CStr, c_char},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

unsafe extern "C" {
    fn txt_install();
    fn txt_default(markdown: i32);
}

pub enum Event {
    Spelling(u64, Vec<[usize; 2]>),
    Open(PathBuf),
    Error(String),
    Success(String),
}
static QUEUE: Mutex<Vec<Event>> = Mutex::new(Vec::new());
static CONTEXT: OnceLock<Context> = OnceLock::new();

#[unsafe(no_mangle)]
extern "C" fn txt_event(kind: i32, value: *const c_char) {
    if value.is_null() {
        return;
    }
    // AppKit retains the string only for the duration of this callback.
    let value = unsafe { CStr::from_ptr(value) };
    let event = match kind {
        0 => Event::Open(std::ffi::OsStr::from_bytes(value.to_bytes()).into()),
        1 => Event::Error(value.to_string_lossy().into_owned()),
        _ => Event::Success(value.to_string_lossy().into_owned()),
    };
    QUEUE.lock().unwrap().push(event);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

pub fn install() {
    unsafe { txt_install() }
}
pub fn set_default(markdown: bool) {
    unsafe { txt_default(markdown.into()) }
}
pub fn events(ctx: &Context) -> Vec<Event> {
    CONTEXT.get_or_init(|| ctx.clone());
    std::mem::take(&mut *QUEUE.lock().unwrap())
}

unsafe extern "C" {
    fn txt_check(bytes: *const u8, length: usize, revision: u64);
    fn txt_learn(bytes: *const u8, length: usize);
    fn txt_guesses(
        bytes: *const u8,
        length: usize,
        context: *mut std::ffi::c_void,
        append: extern "C" fn(*mut std::ffi::c_void, *const c_char),
    );
}

#[unsafe(no_mangle)]
extern "C" fn txt_spelling(revision: u64, ranges: *const [usize; 2], count: usize) {
    // AppKit lends us an array of NSRange pairs until this callback returns.
    let pairs = if count == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(ranges, count) }.to_vec()
    };
    QUEUE.lock().unwrap().push(Event::Spelling(revision, pairs));
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

fn guesses(word: &str) -> Vec<String> {
    extern "C" fn append(out: *mut std::ffi::c_void, guess: *const c_char) {
        // txt_guesses calls this synchronously with the vector below.
        unsafe {
            (*out.cast::<Vec<String>>()).push(CStr::from_ptr(guess).to_string_lossy().into_owned())
        }
    }
    let mut out = Vec::new();
    unsafe {
        txt_guesses(
            word.as_ptr(),
            word.len(),
            std::ptr::from_mut(&mut out).cast(),
            append,
        )
    };
    out
}

use eframe::egui::{self, text_edit::TextEditOutput};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Spelling {
    revision: u64,
    due: Option<Instant>,
    marks: Vec<Range<usize>>,
    menu: Option<(Range<usize>, Vec<String>)>,
}

impl Spelling {
    pub fn reset(&mut self) {
        self.revision += 1;
        self.marks.clear();
        self.menu = None;
        self.due = Some(Instant::now() + Duration::from_millis(350));
    }

    pub fn receive(&mut self, text: &str, revision: u64, pairs: Vec<[usize; 2]>) {
        if revision != self.revision {
            return;
        }
        // Convert sorted UTF-16 ranges to egui character offsets in one pass.
        let mut offsets = text
            .chars()
            .map(char::len_utf16)
            .scan(0, |n, len| {
                *n += len;
                Some(*n)
            })
            .enumerate()
            .peekable();
        let mut index = |target| {
            while offsets.peek().is_some_and(|(_, n)| *n <= target) {
                offsets.next();
            }
            offsets
                .peek()
                .map_or_else(|| text.chars().count(), |(i, _)| *i)
        };
        self.marks = pairs
            .into_iter()
            .map(|[start, len]| index(start)..index(start + len))
            .collect();
    }

    #[cfg(test)]
    pub fn mark_for_test(&mut self, mark: Range<usize>) {
        self.marks = vec![mark];
    }

    /// Drops marks that touch any of these sorted character ranges.
    pub fn skip(&mut self, ranges: &[Range<usize>]) {
        self.marks.retain(|mark| {
            let next = ranges.partition_point(|r| r.end <= mark.start);
            ranges.get(next).is_none_or(|r| r.start >= mark.end)
        });
    }

    pub fn show(
        &mut self,
        ui: &egui::Ui,
        output: &TextEditOutput,
        text: &str,
        read_only: bool,
    ) -> Option<(Range<usize>, String)> {
        if let Some(due) = self.due {
            if Instant::now() < due {
                ui.ctx()
                    .request_repaint_after(due.saturating_duration_since(Instant::now()));
                return None;
            }
            self.due = None;
            if !text.is_empty() {
                unsafe { txt_check(text.as_ptr(), text.len(), self.revision) }
            }
        }
        if self.marks.is_empty() {
            return None;
        }
        let painter = ui.painter().with_clip_rect(output.text_clip_rect);
        let click = output.response.secondary_clicked() && !read_only;
        if click {
            self.menu = None;
        }
        let mut base = 0;
        let mut marks = self.marks.as_slice();
        for row in &output.galley.rows {
            let start = base;
            base += row.char_count_including_newline();
            let rect = row.rect().translate(output.galley_pos.to_vec2());
            if rect.top() > painter.clip_rect().bottom() {
                break;
            }
            if rect.bottom() < painter.clip_rect().top() {
                continue;
            }
            marks = &marks[marks.partition_point(|m| m.end <= start)..];
            for mark in marks.iter().take_while(|m| m.start < base) {
                let left = rect.left() + row.x_offset(mark.start.saturating_sub(start));
                let right = rect.left()
                    + row.x_offset((mark.end - start).min(row.char_count_excluding_newline()));
                let mut x = left.max(painter.clip_rect().left()) + 1.0;
                while x < right.min(painter.clip_rect().right()) {
                    painter.circle_filled(
                        egui::pos2(x, rect.bottom() - 1.0),
                        1.1,
                        egui::Color32::from_rgb(240, 65, 65),
                    );
                    x += 3.5;
                }
                if click
                    && output
                        .response
                        .interact_pointer_pos()
                        .is_some_and(|p| rect.contains(p) && p.x >= left && p.x <= right)
                {
                    let byte = |i| text.char_indices().nth(i).map_or(text.len(), |(b, _)| b);
                    let range = byte(mark.start)..byte(mark.end);
                    self.menu = Some((range.clone(), guesses(&text[range])));
                }
            }
        }
        let mut result = None;
        let mut learned = false;
        if !read_only && let Some((range, choices)) = &self.menu {
            output.response.context_menu(|ui| {
                match suggestion_menu(ui, choices) {
                    Some(Choice::Replace(word)) => result = Some((range.clone(), word)),
                    Some(Choice::Learn) => {
                        let word = &text[range.clone()];
                        unsafe { txt_learn(word.as_ptr(), word.len()) }
                        learned = true;
                    }
                    None => return,
                }
                ui.close();
            });
        }
        if learned {
            // Check again, so every copy of the word loses its mark.
            self.reset();
            ui.ctx().request_repaint();
        }
        result
    }
}

#[derive(Debug, PartialEq)]
enum Choice {
    Replace(String),
    Learn,
}

fn suggestion_menu(ui: &mut egui::Ui, choices: &[String]) -> Option<Choice> {
    // Context menus can inherit a very narrow width from the preceding popup.
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let padding = 2.0 * ui.spacing().button_padding.x;
    let width = choices
        .iter()
        .take(8)
        .map(|word| {
            ui.painter()
                .layout_no_wrap(word.clone(), font.clone(), ui.visuals().text_color())
                .size()
                .x
                + padding
        })
        .fold(156.0_f32, f32::max);
    ui.set_width(width.ceil());
    ui.spacing_mut().item_spacing.y = 2.0;
    if choices.is_empty() {
        ui.weak("No suggestions");
    }
    for choice in choices.iter().take(8) {
        if ui
            .add(
                egui::Button::new(choice)
                    .min_size(egui::vec2(width.ceil(), 24.0))
                    .wrap_mode(egui::TextWrapMode::Extend),
            )
            .clicked()
        {
            return Some(Choice::Replace(choice.clone()));
        }
    }
    ui.separator();
    ui.add(
        egui::Button::new("Learn Spelling")
            .min_size(egui::vec2(width.ceil(), 24.0))
            .wrap_mode(egui::TextWrapMode::Extend),
    )
    .on_hover_text("Adds this word to your Mac's dictionary, for all apps")
    .clicked()
    .then_some(Choice::Learn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_single_line_even_in_a_narrow_popup() {
        let ctx = egui::Context::default();
        let words = [
            "grammar",
            "crammer",
            "grimmer",
            "rammer",
            "grammes",
            "gammer",
            "gramme",
            "electroencephalography",
        ]
        .map(String::from);
        let render = || {
            ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let anchor = ui.button("grammer");
                    egui::Popup::from_response(&anchor)
                        .open(true)
                        .width(36.0)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .show(|ui| {
                            suggestion_menu(ui, &words);
                            assert!(ui.min_rect().width() >= 156.0);
                        });
                });
            })
        };
        render();
        render();
        let output = render();
        let mut rows = vec![];
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape
                && words.iter().any(|w| w == t.galley.text())
            {
                assert_eq!(t.galley.rows.len(), 1);
                assert!(t.pos.x + t.galley.size().x <= shape.clip_rect.right() + 1.0);
                rows.push(t.pos.y);
            }
        }
        assert_eq!(rows.len(), words.len());
        assert!(rows.windows(2).all(|y| y[1] - y[0] >= 23.0));
    }

    // Checks the menu only: learning for real would edit the user's dictionary.
    #[test]
    fn menu_offers_learn_spelling_even_without_suggestions() {
        for words in [vec![], vec!["grammar".to_owned()]] {
            let ctx = egui::Context::default();
            let run = |events| {
                let mut choice = None;
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        choice = choice.take().or(suggestion_menu(ui, &words));
                    });
                });
                (output, choice)
            };
            run(vec![]);
            let (output, choice) = run(vec![]);
            assert_eq!(choice, None);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Learn Spelling" => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            run(vec![egui::Event::PointerMoved(pos), button(true)]);
            assert_eq!(run(vec![button(false)]).1, Some(Choice::Learn));
        }
    }

    #[test]
    fn skipped_ranges_drop_only_the_marks_they_touch() {
        let mut spelling = Spelling {
            marks: vec![0..4, 6..9, 10..12, 20..25],
            ..Default::default()
        };
        spelling.skip(&[4..6, 8..11, 25..30]);
        assert_eq!(spelling.marks, [0..4, 20..25]);
        spelling.skip(&[]);
        assert_eq!(spelling.marks, [0..4, 20..25]);
    }

    #[test]
    fn spelling_tracks_unicode_and_rejects_stale_checks() {
        let mut spelling = Spelling::default();
        let sample = "📄 café tessst grammer";
        spelling.receive(sample, 0, vec![[8, 6], [15, 7]]);
        assert_eq!(spelling.marks, [7..13, 14..21]);
        spelling.reset();
        spelling.receive("other file", 0, vec![[8, 6]]);
        assert!(spelling.marks.is_empty());
    }
}
