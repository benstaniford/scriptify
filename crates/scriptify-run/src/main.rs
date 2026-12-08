//! Runs a script against a selection of files. Launched by the file manager integrations.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "linux.rs")]
mod platform;

#[cfg(any(windows, target_os = "macos"))]
mod logs;
#[cfg(unix)]
mod unix;

use scriptify_core::script::{self, Entry, Script};
use scriptify_core::{scripts_dir, selection};
use serde_json::{json, Value};
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "Usage:
  scriptify-run --script <path> --selection <file> [--background]
  scriptify-run list --json
  scriptify-run open-folder

<file> holds NUL-separated paths and is deleted once read.
--background runs the script inside the selected folder rather than beside it.";

fn main() -> ExitCode {
    match run(env::args_os().skip(1).collect()) {
        // Exit statuses wider than a byte must not wrap round to success.
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(error) => {
            platform::report_error(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<OsString>) -> Result<i32> {
    let words: Vec<_> = args.iter().map(|a| a.to_str().unwrap_or("")).collect();
    match words[..] {
        ["list", "--json"] => list(),
        ["open-folder"] => open_folder(),
        _ => run_script(args),
    }
}

fn run_script(args: Vec<OsString>) -> Result<i32> {
    let (mut script, mut selection_file) = (None, None);
    let (mut background, mut in_terminal) = (false, false);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--script") => script = args.next().map(PathBuf::from),
            Some("--selection") => selection_file = args.next().map(PathBuf::from),
            Some("--background") => background = true,
            // Used by the runner itself, having opened a terminal.
            Some("--in-terminal") => in_terminal = true,
            _ => return Err(USAGE.into()),
        }
    }
    let (Some(script), Some(selection_file)) = (script, selection_file) else {
        return Err(USAGE.into());
    };

    let bytes = fs::read(&selection_file)
        .map_err(|e| format!("Could not read the list of selected files: {e}"))?;
    let _ = fs::remove_file(&selection_file);
    let paths = selection::decode(&bytes)?;
    let cwd = selection::working_dir(&paths, background).ok_or("No files are selected.")?;

    let script: Script = script::load(&script)
        .map_err(|e| format!("Could not read {}: {e}", script.display()))?
        .ok_or_else(|| format!("{} is not a script.", script.display()))?;
    match in_terminal {
        true => platform::run_in_terminal(&script, &paths, cwd),
        false => platform::run(&script, &paths, cwd),
    }
}

fn list() -> Result<i32> {
    let dir = scripts_dir().ok_or("Could not find your home folder.")?;
    let entries = match dir.exists() {
        true => script::scan(&dir)?,
        false => Vec::new(),
    };
    println!("{}", serde_json::to_string_pretty(&to_json(&entries))?);
    Ok(0)
}

fn to_json(entries: &[Entry]) -> Value {
    let entry = |entry: &Entry| match entry {
        Entry::Folder(f) => json!({
            "title": f.title,
            "entries": to_json(&f.entries),
        }),
        Entry::Script(s) => json!({
            "path": s.path.to_string_lossy(),
            "title": s.title,
            "tooltip": s.tooltip,
            "show_window": s.show_window,
        }),
    };
    entries.iter().map(entry).collect()
}

fn open_folder() -> Result<i32> {
    let dir = scripts_dir().ok_or("Could not find your home folder.")?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    open(&dir)?;
    Ok(0)
}

fn open(dir: &Path) -> Result<()> {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(dir).spawn()?;
    Ok(())
}
