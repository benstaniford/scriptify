use crate::Result;
use scriptify_core::script::Script;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Applies the `#!` line itself, so that scripts need not be marked executable.
///
/// `SHOW_WINDOW` is not acted on yet: opening a terminal belongs to the macOS integration.
pub fn run(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    let (program, rest) = match &script.shebang {
        Some(shebang) => (shebang.program.as_str(), shebang.rest.as_ref()),
        None => ("/bin/bash", None),
    };
    let status = Command::new(program)
        .args(rest)
        .arg(&script.path)
        .args(paths)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("Could not start {program}: {e}"))?;
    Ok(status.code().unwrap_or(1))
}

pub fn report_error(message: &str) {
    eprintln!("scriptify: {message}");
}
