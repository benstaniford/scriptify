//! The file used to hand selected paths to the runner: NUL-separated, so that any filename
//! survives and the list can be longer than a command line.

use std::io;
use std::path::{Path, PathBuf};

pub fn encode(paths: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::new();
    for path in paths {
        out.extend_from_slice(&to_bytes(path));
        out.push(0);
    }
    out
}

pub fn decode(bytes: &[u8]) -> io::Result<Vec<PathBuf>> {
    bytes
        .split(|b| *b == 0)
        .filter(|b| !b.is_empty())
        .map(from_bytes)
        .collect()
}

/// Where a script should run: the folder itself for a background click, otherwise the folder
/// holding the first selected item.
pub fn working_dir(paths: &[PathBuf], background: bool) -> Option<&Path> {
    let first = paths.first()?;
    if background {
        return Some(first);
    }
    Some(first.parent().unwrap_or(first))
}

#[cfg(unix)]
fn to_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn from_bytes(bytes: &[u8]) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

#[cfg(not(unix))]
fn to_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

#[cfg(not(unix))]
fn from_bytes(bytes: &[u8]) -> io::Result<PathBuf> {
    String::from_utf8(bytes.to_vec())
        .map(PathBuf::from)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let paths: Vec<PathBuf> = ["a b", "new\nline", "日本"].map(PathBuf::from).into();
        assert_eq!(decode(&encode(&paths)).unwrap(), paths);
        assert!(decode(b"").unwrap().is_empty());
    }

    #[test]
    fn chooses_working_dir() {
        let root = PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" });
        let item = [root.join("a").join("b")];
        assert_eq!(working_dir(&item, false), Some(&*root.join("a")));
        assert_eq!(working_dir(&item, true), Some(&*item[0]));
        assert_eq!(
            working_dir(std::slice::from_ref(&root), false),
            Some(&*root)
        );
        assert_eq!(working_dir(&[], false), None);
    }
}
