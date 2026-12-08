use crate::{logs, unix, Result};
use scriptify_core::script::Script;
use scriptify_core::selection;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, io};

pub fn run(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    if script.show_window {
        open_terminal(script, paths, cwd)
    } else {
        run_hidden(script, paths, cwd)
    }
}

pub fn report_error(message: &str) {
    // Lets automated tests fail rather than wait for someone to close a dialog.
    if env::var_os("SCRIPTIFY_NO_DIALOGS").is_some() {
        eprintln!("scriptify: {message}");
        return;
    }
    let _ = osascript(
        "on run argv
            try
                tell current application to activate
            end try
            display alert \"Scriptify\" message (item 1 of argv) as critical
        end run",
        message,
    )
    .status();
}

/// Opens a terminal that calls back to [`run_in_terminal`].
///
/// Opening a `.command` file, rather than sending Terminal an Apple event, avoids a permission
/// prompt and respects the user's choice of terminal.
fn open_terminal(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    let (selection_path, mut file) = temp_file("selection", 0o600)?;
    file.write_all(&selection::encode(paths))?;

    let background = match paths.first() {
        Some(first) if first == cwd => " --background",
        _ => "",
    };
    let (command_path, mut file) = temp_file("command", 0o700)?;
    write!(
        file,
        "#!/bin/sh\nrm -f -- \"$0\"\nclear\nexec {} --in-terminal --script {} --selection {}{background}\n",
        shell_quote(&env::current_exe()?),
        shell_quote(&script.path),
        shell_quote(&selection_path),
    )?;
    drop(file);

    if !Command::new("open").arg(&command_path).status()?.success() {
        let _ = fs::remove_file(&command_path);
        let _ = fs::remove_file(&selection_path);
        return Err("Could not open a terminal.".into());
    }
    Ok(0)
}

/// Runs in a terminal, which closes on success and waits for a key on failure.
pub fn run_in_terminal(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    print!("\x1b]0;{}\x07", script.title);
    let _ = io::stdout().flush();
    // Ctrl+C should stop the script but leave the runner to report its exit code.
    // (Ignoring Ctrl+C outright would be inherited by the script.)
    unsafe { libc::signal(libc::SIGINT, survive as *const () as libc::sighandler_t) };

    let mut command = unix::command(script, paths, cwd);
    let code = unix::status(&mut command).unwrap_or_else(|error| {
        eprintln!("{error}");
        1
    });
    if code != 0 {
        print!("\nThe script exited with code {code}. Press any key to close this window.");
        let _ = io::stdout().flush();
        wait_for_key();
    }
    close_terminal();
    Ok(code)
}

extern "C" fn survive(_: libc::c_int) {}

fn wait_for_key() {
    let _ = Command::new("stty").args(["-icanon", "-echo"]).status();
    // Ignore anything typed ahead.
    unsafe { libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH) };
    let _ = io::stdin().read(&mut [0; 1]);
    let _ = Command::new("stty").arg("sane").status();
    println!();
}

/// Terminal's default is to keep a window once its shell has exited, so close it by script.
/// Being run from Terminal, this needs no permission to control Terminal.
fn close_terminal() {
    if env::var_os("TERM_PROGRAM").is_none_or(|t| t != "Apple_Terminal") {
        return;
    }
    let Ok(tty) = Command::new("tty").stdin(Stdio::inherit()).output() else {
        return;
    };
    let tty = String::from_utf8_lossy(&tty.stdout).trim().to_owned();
    let mut command = osascript(
        // Once the shell has gone, so that Terminal does not ask whether to stop it.
        "on run argv
            delay 0.5
            tell application \"Terminal\"
                repeat with w in (get every window)
                    try
                        if (count of tabs of w) is 1 and tty of tab 1 of w is (item 1 of argv) then
                            close w
                            return
                        end if
                    end try
                end repeat
            end tell
        end run",
        &tty,
    );
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Leave the terminal's session, to outlive it.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    let _ = command.spawn();
}

/// Runs with no window, keeping the output in a log.
fn run_hidden(script: &Script, paths: &[PathBuf], cwd: &Path) -> Result<i32> {
    let home = env::var_os("HOME").ok_or("HOME is not set.")?;
    let dir = Path::new(&home).join("Library/Logs/Scriptify");
    let (log_path, log) = logs::create(&dir, script)?;

    let mut command = unix::command(script, paths, cwd);
    command
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    let code = unix::status(&mut command)?;
    if code != 0 {
        report_error(&logs::failure_message(script, code, &log_path));
    }
    Ok(code)
}

/// The `PATH` a terminal would have. Programs not started from a terminal get a minimal one,
/// without Homebrew.
fn login_path() -> Option<String> {
    let shell = env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let output = Command::new(shell)
        .args(["-l", "-c", "/usr/bin/printenv PATH"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // The last line, as the user's profile may print something too.
    let text = String::from_utf8(output.stdout).ok()?;
    text.lines()
        .last()
        .filter(|p| p.starts_with('/'))
        .map(String::from)
}

fn osascript(source: &str, argument: &str) -> Command {
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-e", source, argument]);
    command
}

fn temp_file(extension: &str, mode: u32) -> Result<(PathBuf, File)> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let name = format!("scriptify-{}-{time}.{extension}", std::process::id());
    let path = env::temp_dir().join(name);
    let file = File::options()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&path)?;
    Ok((path, file))
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_for_the_shell() {
        assert_eq!(shell_quote(Path::new("/it's $x")), r"'/it'\''s $x'");
    }
}
