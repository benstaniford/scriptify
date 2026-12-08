//! Does what the sandboxed extension cannot.

use crate::{MenuEntry, MenuScript, Reply, Request};
use scriptify_core::script::{self, Entry};
use scriptify_core::{scripts_dir, selection};
use std::error::Error;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, thread};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn handle(request: Request) -> Result<Reply> {
    match request {
        Request::List => return list(),
        Request::OpenFolder => start(runner()?.arg("open-folder"))?,
        Request::Run {
            script,
            paths,
            background,
        } => {
            let paths: Vec<_> = paths.into_iter().map(PathBuf::from).collect();
            let mut command = runner()?;
            command.arg("--script").arg(script);
            command.arg("--selection").arg(write_selection(&paths)?);
            if background {
                command.arg("--background");
            }
            start(&mut command)?;
        }
    }
    Ok(Vec::new())
}

fn list() -> Result<Reply> {
    let dir = scripts_dir().ok_or("Could not find your home folder.")?;
    match script::scan(&dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        entries => Ok(entries?.into_iter().map(menu_entry).collect()),
    }
}

fn menu_entry(entry: Entry) -> MenuEntry {
    match entry {
        Entry::Folder(f) => MenuEntry::Folder {
            title: f.title,
            entries: f.entries.into_iter().map(menu_entry).collect(),
        },
        Entry::Script(s) => MenuEntry::Script(MenuScript {
            title: s.title,
            tooltip: s.tooltip,
            path: s.path.to_string_lossy().into_owned(),
        }),
    }
}

pub fn runner() -> Result<Command> {
    Ok(Command::new(
        env::current_exe()?.with_file_name("scriptify-run"),
    ))
}

fn start(command: &mut Command) -> Result<()> {
    let mut child = command.spawn()?;
    // Otherwise it would remain as a zombie.
    thread::spawn(move || child.wait());
    Ok(())
}

fn write_selection(paths: &[PathBuf]) -> Result<PathBuf> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = env::temp_dir().join(format!("scriptify-{}-{time}", std::process::id()));
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?
        .write_all(&selection::encode(paths))?;
    Ok(path)
}
