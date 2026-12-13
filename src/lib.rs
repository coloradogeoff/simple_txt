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
                renameat_with(CWD, &self.path, CWD, &target, RenameFlags::NOREPLACE)?;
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
            f.sync_all()?;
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

#[cfg(test)]
mod tests {
    use super::*;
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
