//! Web addresses in the source text: underlined, and opened with a ⌘-click.
use eframe::egui::{self, text_edit::TextEditOutput};
use std::ops::Range;

#[derive(Debug, PartialEq)]
pub struct Link {
    /// Character offsets, as used by egui's text layout.
    pub chars: Range<usize>,
    url: String,
}

/// Finds http and https addresses, in order.
pub fn find(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let (mut from, mut counted, mut chars) = (0, 0, 0);
    while let Some(at) = text[from..].find("://").map(|i| from + i) {
        let host = at + 3;
        let scheme = text[from..at]
            .bytes()
            .rev()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        let start = at - scheme;
        let scheme = &text[start..at];
        from = host;
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            continue;
        }
        let rest = address(&text[host..]);
        if !rest.starts_with(|c: char| c.is_alphanumeric() || c == '[') {
            continue;
        }
        from = host + rest.len();
        chars += text[counted..start].chars().count();
        let length = text[start..from].chars().count();
        links.push(Link {
            chars: chars..chars + length,
            url: text[start..from].to_owned(),
        });
        chars += length;
        counted = from;
    }
    links
}

/// The part of `text` that belongs to an address, without the punctuation or
/// Markdown around it. Brackets count only when they are balanced.
fn address(text: &str) -> &str {
    let mut open = Vec::new();
    let mut end = text.len();
    for (i, c) in text.char_indices() {
        let closes = match c {
            '(' | '[' => {
                open.push(c);
                continue;
            }
            ')' => open.pop() != Some('('),
            ']' => open.pop() != Some('['),
            _ => c.is_whitespace() || c.is_control() || "<>\"`|\\^{}".contains(c),
        };
        if closes {
            end = i;
            break;
        }
    }
    text[..end].trim_end_matches(|c| ".,;:!?'*~([…’”".contains(c))
}

/// Underlines the visible links and opens one when it is ⌘-clicked.
pub fn show(ui: &egui::Ui, output: &TextEditOutput, links: &[Link], color: egui::Color32) {
    if links.is_empty() {
        return;
    }
    let painter = ui.painter().with_clip_rect(output.text_clip_rect);
    let pointer = output.response.hover_pos();
    let mut hovered = None;
    let mut base = 0;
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
        let first = links.partition_point(|l| l.chars.end <= start);
        for link in links[first..].iter().take_while(|l| l.chars.start < base) {
            let left = rect.left() + row.x_offset(link.chars.start.saturating_sub(start));
            let right = rect.left()
                + row.x_offset((link.chars.end - start).min(row.char_count_excluding_newline()));
            painter.hline(
                left..=right,
                rect.bottom() - 1.0,
                egui::Stroke::new(1.0_f32, color),
            );
            if pointer.is_some_and(|p| rect.contains(p) && p.x >= left && p.x <= right) {
                hovered = Some(link);
            }
        }
    }
    let Some(link) = hovered else {
        return;
    };
    let command = ui.input(|i| i.modifiers.command);
    if command {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if output.response.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
        }
    }
    output
        .response
        .clone()
        .on_hover_text_at_pointer(if cfg!(target_os = "macos") {
            "⌘-click to open in your browser"
        } else {
            "Ctrl-click to open in your browser"
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_addresses_without_surrounding_punctuation() {
        let urls = |text| find(text).into_iter().map(|l| l.url).collect::<Vec<_>>();
        for (text, expected) in [
            (
                "https://digikey.com/short/08q3q389",
                "https://digikey.com/short/08q3q389",
            ),
            ("See https://a.com/b.", "https://a.com/b"),
            ("[text](https://a.com/b)[^1]", "https://a.com/b"),
            ("(https://a.com/x_(y))", "https://a.com/x_(y)"),
            ("<HTTP://a.com/?q=1&r=2#top>", "HTTP://a.com/?q=1&r=2#top"),
            ("**https://a.com**", "https://a.com"),
            ("| https://a.com|", "https://a.com"),
            ("http://localhost:8080/é", "http://localhost:8080/é"),
        ] {
            assert_eq!(urls(text), [expected], "{text}");
        }
        for text in [
            "https://",
            "https:// a",
            "file:///etc/passwd",
            "xhttps://a.com",
            "a://b",
        ] {
            assert!(urls(text).is_empty(), "{text}");
        }
        // Offsets count characters, not bytes.
        let links = find("é https://a.com\n世界 http://b.com/é, end");
        assert_eq!(links[0].chars, 2..15);
        assert_eq!(links[1].chars, 19..33);
        assert_eq!(links[1].url, "http://b.com/é");
    }
}
