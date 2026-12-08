//! Platform-neutral logic shared by the runner and every file manager integration.

pub mod quoting;
pub mod script;
pub mod selection;
pub mod windows_interpreter;

use std::path::PathBuf;

/// `%USERPROFILE%\scriptify` on Windows, `~/scriptify` elsewhere.
pub fn scripts_dir() -> Option<PathBuf> {
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(home)
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join("scriptify"))
}
