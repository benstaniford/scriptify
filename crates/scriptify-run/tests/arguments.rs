//! Runs real interpreters and checks exactly which arguments reach the script.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NAMES: [&str; 9] = [
    "plain.txt",
    "two  spaces.txt",
    "a[1].txt",
    "a1.txt", // what a[1].txt would match if it were treated as a wildcard
    "amp & caret ^ %PATH%.txt",
    "it's $HOME `x`.txt",
    "{a,b} (c) ~.txt",
    "日本 é.txt",
    "-dash.txt",
];

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("scriptify {name} {id}"));
        fs::create_dir_all(dir.join("files")).unwrap();
        Fixture(dir.canonicalize().map(simplify).unwrap())
    }

    fn files(&self) -> Vec<PathBuf> {
        NAMES
            .map(|n| {
                let path = self.0.join("files").join(n);
                fs::write(&path, "").unwrap();
                path
            })
            .into()
    }

    fn run(&self, body: &str, paths: &[PathBuf], extra: &[&str]) -> Output {
        let script = self.0.join("my script.sh");
        fs::write(&script, body).unwrap();
        let selection = self.0.join("selection");
        fs::write(&selection, scriptify_core::selection::encode(paths)).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_scriptify-run"))
            .arg("--script")
            .arg(&script)
            .arg("--selection")
            .arg(&selection)
            .args(extra)
            .env("SCRIPTIFY_NO_DIALOGS", "1")
            .env("LOCALAPPDATA", &self.0)
            .env("HOME", &self.0)
            .env("PYTHONUTF8", "1")
            .output()
            .unwrap();
        assert!(!selection.exists(), "selection file should be deleted");
        output
    }

    /// Scripts write results to `out` beside themselves, as hidden scripts have no stdout.
    fn out(&self) -> String {
        fs::read_to_string(self.0.join("out"))
            .unwrap()
            .replace("\r\n", "\n")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Drops the `\\?\` prefix that Windows adds when canonicalizing.
fn simplify(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(plain) => plain.into(),
        None => path,
    }
}

fn lines(paths: &[PathBuf], forward_slashes: bool) -> String {
    let line = |p: &Path| match p.to_str().unwrap() {
        p if forward_slashes => p.replace('\\', "/") + "\n",
        p => p.to_owned() + "\n",
    };
    paths.iter().map(|p| line(p)).collect()
}

#[test]
fn bash_receives_each_path_intact() {
    let f = Fixture::new("bash");
    let files = f.files();
    let body =
        "#!/bin/bash\n# SHOW_WINDOW: false\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/out\"\n";
    let output = f.run(body, &files, &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(f.out(), lines(&files, cfg!(windows)));
}

#[test]
fn python_receives_each_path_intact() {
    let f = Fixture::new("python");
    let files = f.files();
    let body = "#!/usr/bin/env python3\n# SHOW_WINDOW: false\n\
        import os, sys\n\
        out = os.path.join(os.path.dirname(sys.argv[0]), 'out')\n\
        with open(out, 'w', encoding='utf-8') as o:\n    print(*sys.argv[1:], sep='\\n', file=o)\n";
    let output = f.run(body, &files, &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(f.out(), lines(&files, false));
}

#[test]
fn working_directory_depends_on_click() {
    let f = Fixture::new("cwd");
    let folder = [f.0.join("files")];
    let body = "# TITLE: t\n# SHOW_WINDOW: false\nbasename \"$PWD\" > \"$(dirname \"$0\")/out\"\n";
    f.run(body, &folder, &["--background"]);
    assert_eq!(f.out(), "files\n");
    f.run(body, &folder, &[]);
    assert!(f.out().starts_with("scriptify cwd"), "{}", f.out());
}

#[test]
fn exit_code_is_returned() {
    let f = Fixture::new("exit");
    let body = "#!/bin/sh\n# SHOW_WINDOW: false\nexit 7\n";
    assert_eq!(f.run(body, &f.files(), &[]).status.code(), Some(7));
}

#[test]
fn list_outputs_json() {
    let f = Fixture::new("list");
    fs::create_dir(f.0.join("scriptify")).unwrap();
    fs::write(f.0.join("scriptify/x.sh"), "# TITLE: Say \"hi\"\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_scriptify-run"))
        .args(["list", "--json"])
        .env("HOME", &f.0)
        .env("USERPROFILE", &f.0)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json[0]["title"], "Say \"hi\"");
    assert_eq!(json[0]["show_window"], true);
}
