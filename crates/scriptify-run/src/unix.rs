use crate::Result;
use scriptify_core::script::Script;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Applies the `#!` line itself, so that scripts need not be marked executable.
pub fn command(script: &Script, paths: &[PathBuf], cwd: &Path) -> Command {
    let (program, rest) = match &script.shebang {
        Some(shebang) => (shebang.program.as_str(), shebang.rest.as_ref()),
        None => ("/bin/bash", None),
    };
    let mut command = Command::new(program);
    command
        .args(rest)
        .arg(&script.path)
        .args(paths)
        .current_dir(cwd);
    command
}

pub fn status(command: &mut Command) -> Result<i32> {
    let status = command.status().map_err(|e| {
        let program = command.get_program().to_string_lossy();
        format!("Could not start {program}: {e}")
    })?;
    Ok(status.code().unwrap_or(1))
}
