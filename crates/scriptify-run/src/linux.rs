//! Linux and others: `SHOW_WINDOW` is ignored, as there is no file manager integration yet.

use crate::{unix, Result};
use scriptify_core::script::Script;
use std::path::{Path, PathBuf};

pub fn run(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    unix::status(&mut unix::command(script, paths, cwd))
}

pub fn run_in_terminal(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    run(script, paths, cwd)
}

pub fn report_error(message: &str) {
    eprintln!("scriptify: {message}");
}
