//! Lossless, conflict-aware file storage for the desktop editor.
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub struct FileState {
    pub path: PathBuf,
    original: Option<Vec<u8>>,
    crlf: bool,
    bom: bool,
}
impl FileState {
    pub fn load(path: &Path) -> io::Result<(Self, String)> {
        let path = if path.exists() {
            fs::canonicalize(path)?
        } else {
            path.to_path_buf()
        };
        let original = match fs::read(&path) {
            Ok(v) => Some(v),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let raw = original.as_deref().unwrap_or_default();
        let bom = raw.starts_with(&[239, 187, 191]);
        let raw = if bom { &raw[3..] } else { raw };
        let source = std::str::from_utf8(raw)
            .map_err(|_| io::Error::other("File is not UTF-8; refusing lossy conversion"))?;
        let crlf = source.contains("\r\n") && !source.replace("\r\n", "").contains('\n');
        let text = if crlf {
            source.replace("\r\n", "\n")
        } else {
            source.into()
        };
        Ok((
            Self {
                path,
                original,
                crlf,
                bom,
            },
            text,
        ))
    }
    fn bytes(&self, text: &str) -> Vec<u8> {
        let mut bytes = if self.bom {
            vec![239, 187, 191]
        } else {
            vec![]
        };
        bytes.extend(if self.crlf {
            text.replace('\n', "\r\n").into_bytes()
        } else {
            text.as_bytes().to_vec()
        });
        bytes
    }
    pub fn dirty(&self, text: &str) -> bool {
        self.bytes(text) != self.original.as_deref().unwrap_or_default()
    }
    pub fn rename(&mut self, name: &str) -> io::Result<()> {
        if name.trim().is_empty()
            || name.contains('\0')
            || Path::new(name).file_name() != Some(name.as_ref())
        {
            return Err(io::Error::other(
                "Enter a single filename without a folder path.",
            ));
        }
        let target = self.path.with_file_name(name);
        if target == self.path {
            return Ok(());
        }
        if let Some(original) = &self.original {
            if !fs::symlink_metadata(&self.path)?.is_file() || fs::read(&self.path)? != *original {
                return Err(io::Error::other("File changed on disk. Rename cancelled."));
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                use rustix::fs::{CWD, RenameFlags, renameat_with};
                match renameat_with(CWD, &self.path, CWD, &target, RenameFlags::NOREPLACE) {
                    Err(e) if unsupported(&e.into()) => rename_reserved(&self.path, &target)?,
                    result => result?,
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            {
                fs::hard_link(&self.path, &target)?;
                fs::remove_file(&self.path)?;
            }
        } else {
            // A path supplied at launch may not have been saved yet.
            for path in [&self.path, &target] {
                match fs::symlink_metadata(path) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                    Ok(_) => {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "File already exists.",
                        ));
                    }
                }
            }
        }
        self.path = target;
        Ok(())
    }
    /// Writes `text` to a new file beside this one, named like Finder's copies.
    /// Never replaces a file, and passes over any path that is `taken`.
    pub fn duplicate(&self, text: &str, taken: impl Fn(&Path) -> bool) -> io::Result<Self> {
        let bytes = self.bytes(text);
        for number in 1..1000 {
            let path = self.path.with_file_name(copy_name(&self.path, number));
            if taken(&path) {
                continue;
            }
            let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let result = (|| {
                if let Ok(m) = fs::metadata(&self.path) {
                    file.set_permissions(m.permissions())?;
                }
                file.write_all(&bytes)?;
                sync(&file)
            })();
            if let Err(e) = result {
                let _ = fs::remove_file(&path);
                return Err(e);
            }
            return Ok(Self {
                path,
                original: Some(bytes),
                crlf: self.crlf,
                bom: self.bom,
            });
        }
        Err(io::Error::other("Too many copies of this file."))
    }
    pub fn save(&mut self, text: &str) -> io::Result<()> {
        let current = match fs::read(&self.path) {
            Ok(v) => Some(v),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if current != self.original {
            return Err(io::Error::other(
                "File changed on disk. Save cancelled to protect those changes.",
            ));
        }
        let bytes = self.bytes(text);
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let tmp = parent.join(format!(
            ".txt-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let result = (|| {
            let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            if let Ok(m) = fs::metadata(&self.path) {
                f.set_permissions(m.permissions())?;
            }
            f.write_all(&bytes)?;
            sync(&f)?;
            fs::rename(&tmp, &self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result?;
        self.original = Some(bytes);
        Ok(())
    }
}

/// Whether the drive lacks an operation, as network drives often do.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn unsupported(error: &io::Error) -> bool {
    use rustix::io::Errno;
    [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::INVAL, Errno::NOSYS]
        .iter()
        .any(|e| error.raw_os_error() == Some(e.raw_os_error()))
}

/// Flushes a file to disk. On macOS `sync_all` asks the drive to empty its own
/// cache, which SMB shares refuse; an ordinary fsync is the most they offer.
fn sync(file: &fs::File) -> io::Result<()> {
    match file.sync_all() {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        Err(e) if unsupported(&e) => Ok(rustix::fs::fsync(file)?),
        result => result,
    }
}

/// Renames without replacing a file, where the drive cannot do so in one step.
/// Creating the target first fails if it exists, so only our own empty
/// placeholder is ever replaced.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn rename_reserved(from: &Path, to: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).create_new(true).open(to)?;
    fs::rename(from, to).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

/// "notes.txt" becomes "notes copy.txt", then "notes copy 2.txt" and so on.
/// A copy of a copy continues the numbering.
fn copy_name(path: &Path, number: usize) -> std::ffi::OsString {
    let stem = path.file_stem().unwrap_or_default();
    let mut name = stem.to_os_string();
    if let Some(stem) = stem.to_str() {
        let unnumbered = stem
            .rsplit_once(' ')
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(stem, |(rest, _)| rest);
        if let Some(base) = unnumbered.strip_suffix(" copy").filter(|b| !b.is_empty()) {
            name = base.into();
        }
    }
    name.push(" copy");
    if number > 1 {
        name.push(format!(" {number}"));
    }
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Set TXT_TEST_DIR to run this on another drive, such as a network share.
    #[test]
    fn save_rename_and_duplicate_work_on_this_drive() {
        let base = std::env::var_os("TXT_TEST_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let dir = base.join(format!(".txt-drive-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let result = std::panic::catch_unwind(|| {
            let (mut file, _) = FileState::load(&dir.join("a.txt")).unwrap();
            file.save("one").unwrap();
            file.save("two").unwrap();
            fs::write(dir.join("taken.txt"), "keep").unwrap();
            assert!(file.rename("taken.txt").is_err());
            file.rename("b.txt").unwrap();
            assert!(!dir.join("a.txt").exists());
            let copy = file.duplicate("three", |_| false).unwrap();
            let read = |path: &Path| fs::read_to_string(path).unwrap();
            assert_eq!(read(&dir.join("b.txt")), "two");
            assert_eq!(read(&copy.path), "three");
            assert_eq!(read(&dir.join("taken.txt")), "keep");
            // Nothing temporary is left behind.
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        });
        fs::remove_dir_all(&dir).unwrap();
        result.unwrap();
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn reserved_rename_never_replaces_a_file() {
        let dir = std::env::temp_dir().join(format!("txt-reserved-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("from.txt"), dir.join("to.txt"));
        fs::write(&from, "from").unwrap();
        fs::write(&to, "to").unwrap();
        assert!(rename_reserved(&from, &to).is_err());
        assert_eq!(fs::read(&to).unwrap(), b"to");
        assert_eq!(fs::read(&from).unwrap(), b"from");
        fs::remove_file(&to).unwrap();
        rename_reserved(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"from");
        // A failed rename removes its placeholder.
        assert!(rename_reserved(&from, &dir.join("gone.txt")).is_err());
        assert!(!dir.join("gone.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_keeps_encoding_and_never_overwrites() {
        for (name, number, expected) in [
            ("notes.txt", 1, "notes copy.txt"),
            ("notes.txt", 2, "notes copy 2.txt"),
            ("notes copy.txt", 2, "notes copy 2.txt"),
            ("notes copy 2.txt", 3, "notes copy 3.txt"),
            ("report 2026.md", 1, "report 2026 copy.md"),
            ("README", 1, "README copy"),
            (".env", 1, ".env copy"),
            (" copy.txt", 1, " copy copy.txt"),
        ] {
            assert_eq!(copy_name(Path::new(name), number), expected);
        }
        let dir = std::env::temp_dir().join(format!("txt-duplicate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("notes.txt");
        fs::write(&source, b"\xef\xbb\xbfone\r\ntwo\r\n").unwrap();
        fs::write(dir.join("notes copy.txt"), "keep").unwrap();
        let (file, text) = FileState::load(&source).unwrap();
        let open = file.path.with_file_name("notes copy 2.txt");
        let copy = file.duplicate(&format!("X{text}"), |p| p == open).unwrap();
        assert_eq!(copy.path.file_name().unwrap(), "notes copy 3.txt");
        assert!(!copy.dirty(&format!("X{text}")));
        assert_eq!(
            fs::read(&copy.path).unwrap(),
            b"\xef\xbb\xbfXone\r\ntwo\r\n"
        );
        assert_eq!(fs::read(dir.join("notes copy.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(&source).unwrap(), b"\xef\xbb\xbfone\r\ntwo\r\n");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn rename_rejects_conflicts_and_paths() {
        let dir = std::env::temp_dir().join(format!("txt-conflicts-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("draft.txt");
        let other = dir.join("other.txt");
        fs::write(&old, "original").unwrap();
        fs::write(&other, "other").unwrap();
        let (mut file, _) = FileState::load(&old).unwrap();
        for name in ["", " ", ".", "..", "../bad", "sub/file", "other.txt"] {
            assert!(file.rename(name).is_err());
        }
        assert_eq!(fs::read(&other).unwrap(), b"other");
        assert_eq!(fs::read(&old).unwrap(), b"original");
        fs::write(&old, "external").unwrap();
        assert!(file.rename("changed.txt").is_err());
        fs::remove_file(old).unwrap();
        fs::remove_file(other).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn storage_is_lossless_and_rejects_conflicts() {
        let p = std::env::temp_dir().join(format!("txt-test-{}", std::process::id()));
        fs::write(&p, b"\xef\xbb\xbffirst\r\nsecond\r\n").unwrap();
        let (mut f, mut text) = FileState::load(&p).unwrap();
        assert!(!f.dirty(&text));
        text.insert(0, 'X');
        f.save(&text).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"\xef\xbb\xbfXfirst\r\nsecond\r\n");
        fs::write(&p, b"external").unwrap();
        assert!(f.save("overwrite").is_err());
        assert_eq!(fs::read(&p).unwrap(), b"external");
        fs::remove_file(&p).unwrap();
    }
    #[test]
    fn rejects_invalid_utf8_and_keeps_mixed_endings() {
        let p = std::env::temp_dir().join(format!("txt-encoding-test-{}", std::process::id()));
        fs::write(&p, b"\xff").unwrap();
        assert!(FileState::load(&p).is_err());
        fs::write(&p, b"one\r\ntwo\nthree").unwrap();
        let (mut f, text) = FileState::load(&p).unwrap();
        assert!(!f.dirty(&text));
        f.save(&text).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"one\r\ntwo\nthree");
        fs::remove_file(&p).unwrap();
    }
    #[test]
    fn new_empty_file_and_missing_directory() {
        let p = std::env::temp_dir().join(format!("txt-new-test-{}", std::process::id()));
        let (mut f, text) = FileState::load(&p).unwrap();
        assert!(text.is_empty());
        f.save(&text).unwrap();
        assert!(p.exists());
        fs::remove_file(&p).unwrap();
        let (mut f, _) = FileState::load(&p.join("absent.txt")).unwrap();
        assert!(f.save("hello").is_err());
    }
}
