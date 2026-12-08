//! Starting `scriptify-run.exe`.

use scriptify_core::selection;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_core::PCWSTR;

pub fn run(script: &Path, paths: &[PathBuf], background: bool) -> io::Result<()> {
    let selection = write_selection(paths)?;
    let mut command = runner()?;
    command.arg("--script").arg(script);
    command.arg("--selection").arg(&selection);
    if background {
        command.arg("--background");
    }
    // Once started, the runner is responsible for deleting the file.
    command.spawn().map(drop).inspect_err(|_| {
        let _ = fs::remove_file(&selection);
    })
}

pub fn open_folder() -> io::Result<()> {
    runner()?.arg("open-folder").spawn().map(drop)
}

fn write_selection(paths: &[PathBuf]) -> io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let name = format!("scriptify-{}-{nanos}.tmp", std::process::id());
    let path = std::env::temp_dir().join(name);
    File::create_new(&path)?.write_all(&selection::encode(paths))?;
    Ok(path)
}

fn runner() -> io::Result<Command> {
    Ok(Command::new(
        dll_path()?.with_file_name("scriptify-run.exe"),
    ))
}

fn dll_path() -> io::Result<PathBuf> {
    let mut module = HMODULE::default();
    let mut buffer = vec![0u16; 32_768];
    let length = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(dll_path as *const u16),
            &mut module,
        )?;
        GetModuleFileNameW(Some(module), &mut buffer) as usize
    };
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(OsString::from_wide(&buffer[..length]).into())
}
