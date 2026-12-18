# txt

A standalone Rust desktop editor for text and Markdown. Launch it from your terminal:

```sh
txt notes.txt draft.md todo.txt
txt --preview notes.md
txt --read-only README.md
txt --wrap 90 draft.txt
```

On macOS, open the installed **~/Applications/txt.app** and press **⌘,** for Settings. Under “Make txt the default editor for”, choose Plain text or Markdown, then approve any macOS prompt. Choose both separately to handle both types. Changing the plain text default may also affect other files macOS classifies as plain text. To switch back, select a file in Finder, press ⌘I, and use Open with → Change All.

Finder sends files to the running app. Markdown files (.md and .markdown) start in Split view. Use the **Editor**, **Split** and **Preview** buttons, or press ⌘P to step through them, independently for each open document. In Split, drag the divider to resize the panes, or double-click it for an even split; the position is remembered. Preview shows only the rendered Markdown and is for reading; Find, Replace and Go to Line return to Split because they work on the source text.

On macOS, txt uses the system spell checker. Right-click a red dotted underline to choose a correction. Turn off **Check spelling while typing** in Settings (⌘,) to hide underlines. Choose **Learn Spelling** in the same menu to accept a word from then on; this adds it to your macOS dictionary, which other apps share. Source code, configuration and data files such as .py, .sh, .json and .csv are not checked, nor are scripts that begin with `#!`. Web addresses are skipped everywhere, and code spans and code blocks are skipped in Markdown files. It does not automatically replace words or require Grammarly.

Soft wrap is on by default at **72 monospace columns**. Open **Settings** in the toolbar (⌘,) to adjust it from 20 to 240, change text size, or choose an appearance. A light dotted line marks where lines wrap. Wrapping changes the display only, without adding newlines. In a narrow window or split preview, the editor wraps to the pane width when it is smaller than the chosen number of columns. “Reset text settings” restores 72 columns and the default text size.

## Build and install on macOS

Requires Rust 1.95 or newer and Xcode command line tools. From the project directory:

```sh
./install.sh
```

This builds an optimized release, creates `~/Applications/txt.app`, and installs the `txt` launcher into `~/bin` (already on this machine's PATH). The launcher returns control to your terminal while the GUI stays open. It resolves relative file paths from the directory you ran it in. Launch errors are recorded in `$TMPDIR/txt-$(id -u).log`. `txt --help` and `txt --version` print directly in the terminal.

To build and run without installing:

```sh
cargo run --release -- notes.txt
```

A nonexistent filename opens an empty document and is created when you save. Paths containing spaces work normally. Use `txt -- -filename.txt` for a filename beginning with `-`. Each invocation opens one independent window; pass multiple file paths to open them together. Open… also accepts multiple files, and you can drag several files into a window. Files already open in that window are selected instead of opened twice.

## Editing and viewing

- A resizable left sidebar lists open documents in full-width rows with subtle selection and an unsaved-change dot. Hover over a row to reveal its close button. Click a file to switch; its selection, undo history, and scroll position stay separate. Hide/show the sidebar with ⌘⇧B, and switch files with Ctrl+Tab / Ctrl+Shift+Tab.
- Under **Open Files**, double-click a filename or right-click it and choose **Rename…**. Type a new name and press Return, or Esc to cancel. The extension stays in place unless you edit it. Renaming keeps unsaved edits in memory. Use Save As for untitled documents.
- Right-click an open file and choose **Duplicate** to copy it, including unsaved edits, to a new file in the same folder (“notes copy.txt”) and open the copy. The original is left as it was.
- The sidebar’s folder view sits below Open Files. Click a folder to expand it, or double-click to go inside; double-click a file to open it. Click the folder’s name for the folders above it, Home, the current file’s folder, or **Choose Folder…**, and use ↑ to go up a level. The arrow beside the name collapses the view. Right-click an item for **Reveal in Finder** and **Copy Path**. Hidden items are left out, and files that are not text, such as images, are dimmed. The folder is remembered across launches.
- New, Open, Save, Save As, and drag files into the window. New and Open retain your other documents and their unsaved edits.
- The 10 most recently opened or saved files appear under **Recent Files** at the bottom of the sidebar and in File → Open Recent. Recent Files starts collapsed on each launch. The list is saved across launches, with the most recent first. Hover over a filename to see its full path, or to reveal the × that removes it from the list. Right-click a recent file, or use File → Open Recent, to choose **Clear Recent Files**. Removing entries never deletes the files.
- Window position and size are restored on the next launch using eframe’s native window persistence; saved placement is adjusted to available monitors.
- Standard selection, word navigation, clipboard, undo and redo through egui's text editor.
- Find highlights all matches in amber while the search bar is open. Previous and Next select a match in deeper amber. Replace one match or all matches.
- The status bar shows the current file’s full path, with your home folder as `~`. Long paths are shortened from the start so the filename stays visible. Hover for the complete path, click to copy it, or right-click for **Copy Path** and, on macOS, **Reveal in Finder**.
- **Help → Markdown Cheatsheet** opens a floating window showing common Markdown beside how it renders. Click an example to copy it, then paste it into your document.
- Line numbers beside the source, on by default. Wrapped lines are numbered once. Turn off **Show line numbers** in Settings (⌘,) to hide them.
- Web addresses (http and https) in the source are underlined. ⌘-click one to open it in your default browser; a plain click still places the cursor.
- Go to line, line/column and word counts, modified-file marker.
- A compact toolbar provides Find, Editor/Split/Preview views, and a Settings popover. Advanced controls stay out of the writing area. Find shows replacement controls on demand.
- System, Light, and Dark appearances with separate surface colors; macOS system UI fonts and Menlo for editing (with portable font fallbacks). The editor is a continuous canvas without an inset black box.
- Font-size control, optional soft wrapping, horizontal scrolling when wrapping is off, and a visible drop target when dragging files over the window.
- Side-by-side CommonMark preview with distinct heading sizes, nested lists, task lists, quotations, tables, footnotes, strikethrough, inline emphasis/code, and clickable links with destination tooltips. Fenced code has syntax highlighting and a copy button. Preview text scales with editor zoom and follows the light/dark theme.
- Unsaved-change confirmation when closing a modified document or quitting. Quit checks every modified document; canceling keeps all edits in memory.
- UTF-8 validation; preservation of existing CRLF/LF endings and byte order marks on ordinary Save. Save As uses the chosen destination's encoding convention, or UTF-8/LF for a new file.
- Atomic replacement on Save, original permission preservation, symlink target resolution, and refusal to overwrite a file whose bytes changed externally since opening.

The preview uses egui_commonmark with pulldown-cmark for CommonMark parsing and GitHub-style extensions. HTML is displayed as inert text; images, math typesetting, and Mermaid diagrams are not enabled. Source text remains fully editable. The case-insensitive search option folds ASCII A–Z; other scripts match exactly. Window geometry, recent-file history, appearance, sidebar visibility, text size, and wrap settings persist across launches. An explicit `--wrap N` overrides the saved wrap setting for that launch. Open document contents are not restored after quitting; save changes before closing. The app keeps open documents in memory; it is intended for ordinary text documents, not multi-gigabyte logs. File and editing commands live in the in-window menus.

## Shortcuts

Use Command on macOS and Ctrl on other platforms.

| Shortcut | Action |
| --- | --- |
| Cmd+N / Cmd+O | New / Open |
| Cmd+S / Cmd+Shift+S | Save / Save As |
| Cmd+Z / Cmd+Shift+Z | Undo / Redo |
| Cmd+X / Cmd+C / Cmd+V | Cut / Copy / Paste |
| Cmd+A | Select all |
| Cmd+F | Find and replace |
| Cmd+G / Cmd+Shift+G | Next / previous match |
| Cmd+L | Go to line |
| Cmd+P | Switch Editor / Split / Preview |
| Cmd+Shift+B | Show/hide sidebar |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous file |
| Cmd+Comma | Settings |
| Cmd+Plus / Cmd+Minus | Change font size |
| Cmd+W / Cmd+Q | Close current file / Quit |
| F1 | Keyboard shortcuts |
| Escape | Close search/help/cheatsheet/go-to-line |

## Implementation and upstream projects

The UX uses [ceorkm’s macOS design skill](https://github.com/ceorkm/macos-design-skill) as a reference for layout, compact typography, progressive disclosure, separate appearance palettes, and keyboard access. Window decorations are provided by macOS; the app’s controls are rendered by egui. System fonts are loaded from macOS at runtime and are not bundled.

The Markdown viewer uses [egui_commonmark](https://github.com/lampsitter/egui_commonmark) 0.22 (MIT/Apache-2.0), the release compatible with egui 0.33, with syntect for code highlighting. It replaces the original line-based parser and renders directly to native egui widgets.

The GUI and editor use [egui/eframe](https://github.com/emilk/egui), with [rfd](https://github.com/PolyMeilex/rfd) for native file dialogs and [arboard](https://github.com/1Password/arboard) for the Edit menu clipboard. Dependencies are locked in Cargo.lock. [Microsoft Edit](https://github.com/microsoft/edit) and [Hecto](https://github.com/pflenker/hecto) were researched as editor references; this is an original application built on egui rather than a fork of either. Dependency licenses remain with their respective authors.

Release builds use thin LTO and strip debug symbols. The GUI repaints on input, not on a continuous timer. Document statistics update when content changes; the Markdown viewer retains its syntax-highlighting cache between frames. No browser engine, background network requests, or language server is involved.

## Verification

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```

Tests drive the actual egui interface headlessly, including typing, Unicode search/replace, read-only selection, preview, and unsaved-change gating. Storage tests exercise encoding round trips and conflict rejection. Multi-document tests click sidebar entries, verify independent undo and saves, check duplicate-file handling, exercise cancel/save/discard through the unsaved-changes dialog, and round-trip the recent-file history through storage. Shortcut tests verify sidebar visibility, document cycling, the appearance popover, search focus, and Escape cancellation. Preferences are included in the storage round-trip test. Layout regression tests inspect rendered text positions at normal and narrow widths, with zoom, both themes, tables, nested lists, and wrapping off. They check that the preview stays beside the editor and stacks its document blocks vertically.
