use crate::{logs, Result};
use scriptify_core::quoting;
use scriptify_core::script::Script;
use scriptify_core::windows_interpreter::{self, Host};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, ptr};
use windows_sys::Win32::Foundation::BOOL;
use windows_sys::Win32::System::Console::{
    AllocConsole, FlushConsoleInputBuffer, SetConsoleCtrlHandler, SetConsoleMode, SetConsoleTitleW,
    CTRL_BREAK_EVENT, CTRL_C_EVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn run(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    let interpreter = windows_interpreter::resolve(script.shebang.as_ref(), &System)
        .map_err(|e| e.to_string())?;
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let paths: Vec<String> = paths.iter().map(|p| text(p)).collect();
    let args = interpreter.command_args(&text(&script.path), &paths);
    let args = quoting::quote_all(&interpreter.program, &args).map_err(|e| e.to_string())?;

    let mut command = Command::new(&interpreter.program);
    command.current_dir(cwd);
    for arg in args {
        command.raw_arg(arg);
    }
    if script.show_window {
        run_visible(script, command)
    } else {
        run_hidden(script, command)
    }
}

/// The runner opens its own console, so is never called back from one.
pub fn run_in_terminal(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    run(script, paths, cwd)
}

pub fn report_error(message: &str) {
    // Lets automated tests fail rather than wait for someone to close a dialog.
    if env::var_os("SCRIPTIFY_NO_DIALOGS").is_some() {
        eprintln!("scriptify: {message}");
        return;
    }
    let (message, caption) = (wide(message), wide("Scriptify"));
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            message.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

/// Runs in a new console, which closes on success and waits for a key on failure.
fn run_visible(script: &Script, mut command: Command) -> Result<i32> {
    unsafe {
        AllocConsole();
        SetConsoleTitleW(wide(&script.title).as_ptr());
        SetConsoleCtrlHandler(Some(survive_ctrl_c), 1);
    }
    // Opened explicitly because the handles inherited from Explorer may not be usable.
    let open = |name| File::options().read(true).write(true).open(name);
    let (mut input, mut output) = (open("CONIN$")?, open("CONOUT$")?);

    let code = command
        .stdin(input.try_clone()?)
        .stdout(output.try_clone()?)
        .stderr(output.try_clone()?)
        .status()
        .map_err(|e| start_error(&command, e))?
        .code()
        .unwrap_or(1);

    if code != 0 {
        write!(
            output,
            "\r\nThe script exited with code {code}. Press any key to close this window."
        )?;
        unsafe {
            // Deliver single key presses, ignoring any typed ahead.
            SetConsoleMode(input.as_raw_handle(), 0);
            FlushConsoleInputBuffer(input.as_raw_handle());
        }
        let _ = input.read(&mut [0; 16]);
    }
    Ok(code)
}

/// Ctrl+C should stop the script but leave the runner to report its exit code.
/// (Ignoring Ctrl+C outright would be inherited by the script.)
unsafe extern "system" fn survive_ctrl_c(event: u32) -> BOOL {
    BOOL::from(event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT)
}

/// Runs with no window, keeping the output in a log.
fn run_hidden(script: &Script, mut command: Command) -> Result<i32> {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set.")?)
        .join("Scriptify")
        .join("logs");
    let (log_path, log) = logs::create(&dir, script)?;

    let code = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()
        .map_err(|e| start_error(&command, e))?
        .code()
        .unwrap_or(1);
    if code != 0 {
        report_error(&logs::failure_message(script, code, &log_path));
    }
    Ok(code)
}

fn start_error(command: &Command, error: std::io::Error) -> String {
    format!(
        "Could not start {}: {error}",
        command.get_program().to_string_lossy()
    )
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct System;

impl Host for System {
    fn is_file(&self, path: &str) -> bool {
        Path::new(path).is_file()
    }

    fn find_on_path(&self, file_name: &str) -> Vec<String> {
        let path = env::var_os("PATH").unwrap_or_default();
        env::split_paths(&path)
            // A relative entry would let the selected folder supply the interpreter.
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(file_name))
            // Store aliases cannot be followed by is_file(), only seen by symlink_metadata().
            .filter(|p| p.symlink_metadata().is_ok_and(|m| !m.is_dir()))
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    fn bash_override(&self) -> Option<String> {
        env::var("SCRIPTIFY_BASH").ok().filter(|s| !s.is_empty())
    }
}
