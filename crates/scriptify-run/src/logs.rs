//! Logs of scripts that run without a window.

use crate::Result;
use scriptify_core::script::Script;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LOGS_KEPT: usize = 50;

/// Starts a log in `dir`, deleting the oldest to make room.
pub fn create(dir: &Path, script: &Script) -> Result<(PathBuf, File)> {
    fs::create_dir_all(dir)?;
    prune(dir);
    let name = script
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let path = dir.join(format!("{name}-{time}-{}.log", std::process::id()));
    let file = File::create(&path)?;
    Ok((path, file))
}

pub fn failure_message(script: &Script, code: i32, log: &Path) -> String {
    format!(
        "\"{}\" exited with code {code}.\n\nIts output is in:\n{}",
        script.title,
        log.display()
    )
}

fn prune(dir: &Path) {
    let mut logs: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    logs.sort();
    let excess = (logs.len() + 1).saturating_sub(LOGS_KEPT);
    for (_, path) in &logs[..excess] {
        let _ = fs::remove_file(path);
    }
}
