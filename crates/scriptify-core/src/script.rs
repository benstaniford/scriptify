//! Finding scripts and reading their menu tags.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const HEAD_BYTES: u64 = 8 * 1024;
/// How many submenus deep to look. The whole menu is read whenever it opens, so this must be quick.
const MAX_DEPTH: usize = 5;
const COMMENT_PREFIXES: [&str; 3] = ["#", "//", "--"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub path: PathBuf,
    pub title: String,
    pub tooltip: Option<String>,
    pub show_window: bool,
    pub shebang: Option<Shebang>,
}

/// A `#!` line. As on Unix, everything after the program is kept as one string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shebang {
    pub program: String,
    pub rest: Option<String>,
}

impl Shebang {
    fn parse(line: &str) -> Option<Self> {
        let line = line.strip_prefix("#!")?.trim();
        // Windows paths may contain spaces, so end the program at ".exe" if there is one.
        let is_drive_path = line.as_bytes().get(1) == Some(&b':');
        let exe_end = line.to_ascii_lowercase().find(".exe").map(|i| i + 4);
        let end = match exe_end {
            Some(end) if is_drive_path => end,
            _ => line.find(char::is_whitespace).unwrap_or(line.len()),
        };
        let (program, rest) = line.split_at(end);
        let rest = rest.trim();
        (!program.is_empty()).then(|| Shebang {
            program: program.to_owned(),
            rest: (!rest.is_empty()).then(|| rest.to_owned()),
        })
    }
}

/// Something in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Folder(Folder),
    Script(Script),
}

/// A submenu. There is always a script somewhere inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub title: String,
    pub entries: Vec<Entry>,
}

/// Lists the scripts in `dir` and the folders that contain any: folders first, each sorted by
/// title. Unreadable files and folders are skipped.
pub fn scan(dir: &Path) -> io::Result<Vec<Entry>> {
    scan_within(dir, &mut Vec::new())
}

/// `ancestors` are the folders being scanned, so that links cannot make the menu endless.
fn scan_within(dir: &Path, ancestors: &mut Vec<PathBuf>) -> io::Result<Vec<Entry>> {
    let real_dir = dir.canonicalize()?;
    if ancestors.len() > MAX_DEPTH || ancestors.contains(&real_dir) {
        return Ok(Vec::new());
    }
    let (mut folders, mut scripts) = (Vec::new(), Vec::new());
    let children = fs::read_dir(dir)?;
    ancestors.push(real_dir);
    for path in children.flatten().map(|entry| entry.path()) {
        if is_hidden(&path) {
            continue;
        }
        if path.is_dir() {
            let entries = scan_within(&path, ancestors).unwrap_or_default();
            if !entries.is_empty() {
                let name = path.file_name().unwrap_or_default();
                let title = name.to_string_lossy().into_owned();
                folders.push(Folder { title, entries });
            }
        } else if path.is_file() {
            scripts.extend(load(&path).ok().flatten());
        }
    }
    ancestors.pop();
    folders.sort_by_cached_key(|f| (f.title.to_lowercase(), f.title.clone()));
    scripts.sort_by_cached_key(|s| (s.title.to_lowercase(), s.path.clone()));
    let folders = folders.into_iter().map(Entry::Folder);
    Ok(folders
        .chain(scripts.into_iter().map(Entry::Script))
        .collect())
}

/// Reads one script. `Ok(None)` means the file is not a script.
pub fn load(path: &Path) -> io::Result<Option<Script>> {
    let mut head = Vec::new();
    File::open(path)?.take(HEAD_BYTES).read_to_end(&mut head)?;
    Ok(parse(path, &head))
}

fn parse(path: &Path, head: &[u8]) -> Option<Script> {
    if head.contains(&0) {
        return None; // binary
    }
    let text = String::from_utf8_lossy(head);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let shebang = text.lines().next().and_then(Shebang::parse);
    let (mut title, mut tooltip, mut show_window) = (None, None, None);
    for (key, value) in text.lines().filter_map(tag) {
        // The first usable occurrence of each tag wins.
        if key.eq_ignore_ascii_case("TITLE") {
            title.get_or_insert_with(|| value.to_owned());
        } else if key.eq_ignore_ascii_case("TOOLTIP") {
            tooltip.get_or_insert_with(|| value.to_owned());
        } else if key.eq_ignore_ascii_case("SHOW_WINDOW") {
            show_window = show_window.or(parse_bool(value));
        }
    }

    if shebang.is_none() && title.is_none() {
        return None;
    }
    Some(Script {
        path: path.to_owned(),
        title: match title {
            Some(title) => title,
            None => path.file_stem()?.to_string_lossy().into_owned(),
        },
        tooltip,
        show_window: show_window.unwrap_or(true),
        shebang,
    })
}

fn tag(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let comment = COMMENT_PREFIXES
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))?;
    let (key, value) = comment.split_once(':')?;
    let value = value.trim();
    (!value.is_empty()).then_some((key.trim(), value))
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

fn is_hidden(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with('.') || name.ends_with('~') || has_hidden_attribute(path)
}

#[cfg(windows)]
fn has_hidden_attribute(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
    fs::metadata(path).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

#[cfg(not(windows))]
fn has_hidden_attribute(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_text(text: &str) -> Option<Script> {
        parse(Path::new("dir/my-script.sh"), text.as_bytes())
    }

    #[test]
    fn reads_all_tags() {
        let s = parse_text(
            "#!/bin/bash\n# TITLE: Do: it\n# TOOLTIP: Does it\n# SHOW_WINDOW: false\necho\n",
        )
        .unwrap();
        assert_eq!(s.title, "Do: it");
        assert_eq!(s.tooltip.as_deref(), Some("Does it"));
        assert!(!s.show_window);
        assert_eq!(s.shebang.unwrap().program, "/bin/bash");
    }

    #[test]
    fn tolerates_bom_crlf_case_and_other_comment_styles() {
        let s = parse_text(
            "\u{feff}#!/usr/bin/env node\r\n// title: Hi\r\n-- Show_Window: NO\r\n#ToolTip:x\r\n",
        )
        .unwrap();
        assert_eq!(s.title, "Hi");
        assert_eq!(s.tooltip.as_deref(), Some("x"));
        assert!(!s.show_window);
        assert_eq!(s.shebang.unwrap().rest.as_deref(), Some("node"));
    }

    #[test]
    fn applies_defaults() {
        let s = parse_text("#!/bin/sh\n# TITLE:\n# SHOW_WINDOW: maybe\n").unwrap();
        assert_eq!(s.title, "my-script");
        assert_eq!(s.tooltip, None);
        assert!(s.show_window);
    }

    #[test]
    fn title_alone_makes_a_script_but_plain_text_does_not() {
        assert!(parse_text("# TITLE: Yes\n").is_some());
        assert!(parse_text("# Readme\nTITLE: not a comment\n").is_none());
        assert!(parse_text("").is_none());
        assert!(parse_text("#!/bin/sh\n\0").is_none());
    }

    #[test]
    fn first_tag_wins() {
        assert_eq!(parse_text("# TITLE: A\n# TITLE: B\n").unwrap().title, "A");
    }

    #[test]
    fn shebang_windows_path_with_spaces() {
        let s = Shebang::parse(r"#!C:\Program Files\Py\python.exe -u").unwrap();
        assert_eq!(s.program, r"C:\Program Files\Py\python.exe");
        assert_eq!(s.rest.as_deref(), Some("-u"));
        assert_eq!(Shebang::parse("#!  "), None);
    }

    #[test]
    fn scan_filters_and_sorts() {
        let dir = std::env::temp_dir().join(format!("scriptify-scan-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub.sh")).unwrap();
        for (name, body) in [
            ("1.sh", "# TITLE: beta"),
            ("2.sh", "# TITLE: Alpha"),
            (".hidden.sh", "# TITLE: hidden"),
            ("old.sh~", "# TITLE: backup"),
            ("README.md", "hello"),
        ] {
            fs::write(dir.join(name), body).unwrap();
        }
        let entries = scan(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(outline(&entries), "Alpha beta");
    }

    /// Titles, with the contents of folders in brackets.
    fn outline(entries: &[Entry]) -> String {
        let outlines: Vec<_> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Script(s) => s.title.clone(),
                Entry::Folder(f) => format!("{}({})", f.title, outline(&f.entries)),
            })
            .collect();
        outlines.join(" ")
    }

    #[test]
    fn scan_nests_folders_that_contain_scripts() {
        let dir = std::env::temp_dir().join(format!("scriptify-nest-{}", std::process::id()));
        for path in [
            "a.sh",
            "Zip/z.sh",
            "images/i.sh",
            "images/web/w.sh",
            "only/nested/n.sh",
            ".git/hidden.sh",
            "1/2/3/4/5/deepest.sh",
            "1/2/3/4/5/6/too-deep.sh",
        ] {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "#!/bin/sh").unwrap();
        }
        fs::create_dir_all(dir.join("empty/empty")).unwrap();
        fs::create_dir_all(dir.join("docs")).unwrap();
        fs::write(dir.join("docs/README.md"), "hello").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&dir, dir.join("Zip/loop")).unwrap();
            symlink(dir.join("images/web"), dir.join("link")).unwrap();
        }

        let entries = scan(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        let link = if cfg!(unix) { "link(w) " } else { "" };
        assert_eq!(
            outline(&entries),
            format!("1(2(3(4(5(deepest))))) images(web(w) i) {link}only(nested(n)) Zip(z) a")
        );
    }
}
