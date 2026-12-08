//! Choosing what runs a script on Windows, where nothing understands `#!` natively.
//!
//! Paths are plain strings and the filesystem is behind [`Host`], so this is testable anywhere.

use crate::script::Shebang;
use std::fmt;

pub const DEFAULT_BASH: &str = r"C:\Program Files\Git\bin\bash.exe";
const GIT_ROOT: &str = r"C:\Program Files\Git\";
const GIT_USR_BIN: &str = r"C:\Program Files\Git\usr\bin\";

pub trait Host {
    fn is_file(&self, path: &str) -> bool;
    /// Every match for `file_name` on `PATH`, in order.
    fn find_on_path(&self, file_name: &str) -> Vec<String>;
    /// The user's alternative to [`DEFAULT_BASH`], if any.
    fn bash_override(&self) -> Option<String>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct Interpreter {
    pub program: String,
    pub args: Vec<String>,
    /// Pass `C:/dir/file` rather than `C:\dir\file`.
    pub forward_slashes: bool,
}

impl Interpreter {
    /// Everything that follows the program on the command line.
    pub fn command_args(&self, script: &str, paths: &[String]) -> Vec<String> {
        let files = std::iter::once(script)
            .chain(paths.iter().map(String::as_str))
            .map(|p| {
                if self.forward_slashes {
                    p.replace('\\', "/")
                } else {
                    p.to_owned()
                }
            });
        self.args.iter().cloned().chain(files).collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct NotFound {
    pub name: String,
    pub looked_in: String,
}

impl fmt::Display for NotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Could not find \"{}\", which is needed to run this script.\n\nLooked in: {}",
            self.name, self.looked_in
        )
    }
}

pub fn resolve(shebang: Option<&Shebang>, host: &dyn Host) -> Result<Interpreter, NotFound> {
    let Some((program, mut args)) = shebang.and_then(split) else {
        return bash(Vec::new(), host);
    };
    let file_name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    let lower = file_name.to_ascii_lowercase();
    let name = lower.strip_suffix(".exe").unwrap_or(&lower);

    let found = if is_drive_path(&program) && host.is_file(&program) {
        Some(program.clone())
    } else if matches!(name, "bash" | "sh") {
        // Not searched for on PATH, where Windows' own bash.exe would start WSL.
        return bash(args, host);
    } else {
        find(name, host)
    };

    let program = found.ok_or_else(|| NotFound {
        name: name.to_owned(),
        looked_in: format!("PATH, {GIT_USR_BIN}"),
    })?;
    if matches!(name, "pwsh" | "powershell") && !args.iter().any(|a| is_file_switch(a)) {
        args.push("-File".to_owned());
    }
    Ok(Interpreter {
        forward_slashes: starts_with_ignore_case(&program, GIT_ROOT),
        program,
        args,
    })
}

fn bash(args: Vec<String>, host: &dyn Host) -> Result<Interpreter, NotFound> {
    let program = host
        .bash_override()
        .unwrap_or_else(|| DEFAULT_BASH.to_owned());
    if !host.is_file(&program) {
        return Err(NotFound {
            name: "bash".to_owned(),
            looked_in: program,
        });
    }
    Ok(Interpreter {
        program,
        args,
        forward_slashes: true,
    })
}

/// Splits a shebang into program and arguments, seeing through `/usr/bin/env`.
fn split(shebang: &Shebang) -> Option<(String, Vec<String>)> {
    let rest = shebang.rest.as_deref().unwrap_or_default();
    let mut words = rest.split_whitespace().map(str::to_owned);
    if shebang.program.rsplit('/').next() != Some("env") {
        return Some((shebang.program.clone(), words.collect()));
    }
    let program = words.find(|w| w != "-S" && w != "--split-string")?;
    Some((program, words.collect()))
}

fn find(name: &str, host: &dyn Host) -> Option<String> {
    let candidates: &[&str] = match name {
        "python3" => &["python3", "python", "py"],
        "python" => &["python", "python3", "py"],
        _ => &[name],
    };
    let hits: Vec<String> = candidates
        .iter()
        .flat_map(|c| host.find_on_path(&format!("{c}.exe")))
        .collect();
    // Windows ships a placeholder python.exe that just opens the Microsoft Store.
    let is_store = |p: &str| p.to_ascii_lowercase().contains(r"\microsoft\windowsapps\");
    let git = || Some(format!("{GIT_USR_BIN}{name}.exe")).filter(|p| host.is_file(p));
    hits.iter()
        .find(|p| !is_store(p))
        .cloned()
        .or_else(git)
        .or_else(|| hits.first().cloned())
}

fn is_drive_path(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':')
}

fn is_file_switch(arg: &str) -> bool {
    arg.eq_ignore_ascii_case("-File") || arg.eq_ignore_ascii_case("-f")
}

fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORE: &str = r"C:\Users\x\AppData\Local\Microsoft\WindowsApps\python3.exe";

    struct Fake {
        files: Vec<&'static str>,
        path: Vec<&'static str>,
        bash: Option<&'static str>,
    }

    impl Host for Fake {
        fn is_file(&self, path: &str) -> bool {
            self.files.contains(&path)
        }
        fn find_on_path(&self, file_name: &str) -> Vec<String> {
            self.path
                .iter()
                .filter(|p| p.rsplit('\\').next() == Some(file_name))
                .map(|p| p.to_string())
                .collect()
        }
        fn bash_override(&self) -> Option<String> {
            self.bash.map(str::to_owned)
        }
    }

    fn host(files: &[&'static str], path: &[&'static str]) -> Fake {
        Fake {
            files: files.to_vec(),
            path: path.to_vec(),
            bash: None,
        }
    }

    fn run(program: &str, rest: &str, host: &Fake) -> Result<Interpreter, NotFound> {
        let shebang = Shebang {
            program: program.into(),
            rest: (!rest.is_empty()).then(|| rest.into()),
        };
        resolve(Some(&shebang), host)
    }

    #[test]
    fn bash_is_the_default_and_never_wsl() {
        let h = host(&[DEFAULT_BASH], &[r"C:\Windows\System32\bash.exe"]);
        assert_eq!(resolve(None, &h).unwrap().program, DEFAULT_BASH);
        for (program, rest) in [
            ("/bin/bash", ""),
            ("/bin/sh", ""),
            ("/usr/bin/env", "bash"),
            ("/usr/bin/env", ""),
        ] {
            let i = run(program, rest, &h).unwrap();
            assert_eq!(i.program, DEFAULT_BASH);
            assert!(i.forward_slashes);
        }
        assert_eq!(run("/bin/bash", "-e -x", &h).unwrap().args, ["-e", "-x"]);
    }

    #[test]
    fn missing_bash_says_where_it_looked() {
        let error = resolve(None, &host(&[], &[])).unwrap_err();
        assert!(error.to_string().contains(DEFAULT_BASH));
    }

    #[test]
    fn bash_can_be_overridden() {
        let mut h = host(&[r"D:\bash.exe"], &[]);
        h.bash = Some(r"D:\bash.exe");
        assert_eq!(resolve(None, &h).unwrap().program, r"D:\bash.exe");
    }

    #[test]
    fn python_falls_back_and_avoids_the_store_stub() {
        let h = host(&[], &[STORE, r"C:\Py\python.exe"]);
        let i = run("/usr/bin/env", "-S python3 -u", &h).unwrap();
        assert_eq!(i.program, r"C:\Py\python.exe");
        assert_eq!(i.args, ["-u"]);
        assert!(!i.forward_slashes);
        let only_store = host(&[], &[STORE]);
        assert_eq!(
            run("/usr/bin/python3", "", &only_store).unwrap().program,
            STORE
        );
    }

    #[test]
    fn explicit_windows_path() {
        let h = host(&[r"C:\Py 3\python.exe"], &[]);
        assert_eq!(
            run(r"C:\Py 3\python.exe", "", &h).unwrap().program,
            r"C:\Py 3\python.exe"
        );
    }

    #[test]
    fn git_tools_and_powershell() {
        let perl = r"C:\Program Files\Git\usr\bin\perl.exe";
        let h = host(&[perl], &[r"C:\pwsh\pwsh.exe"]);
        assert!(run("/usr/bin/perl", "", &h).unwrap().forward_slashes);
        assert_eq!(run("/usr/bin/env", "pwsh", &h).unwrap().args, ["-File"]);
        assert_eq!(run("/usr/bin/env", "ruby", &h).unwrap_err().name, "ruby");
    }

    #[test]
    fn converts_slashes_for_git_bash_only() {
        let mut i = resolve(None, &host(&[DEFAULT_BASH], &[])).unwrap();
        let paths = [r"C:\a b".to_owned(), r"\\srv\x".to_owned()];
        assert_eq!(
            i.command_args(r"C:\s.sh", &paths),
            ["C:/s.sh", "C:/a b", "//srv/x"]
        );
        i.forward_slashes = false;
        assert_eq!(
            i.command_args(r"C:\s.sh", &paths[..1]),
            [r"C:\s.sh", r"C:\a b"]
        );
    }
}
