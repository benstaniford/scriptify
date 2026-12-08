//! Windows command-line construction.

use std::fmt;

/// Windows' limit for a command line, in UTF-16 units including the terminator.
const MAX_COMMAND_LINE: usize = 32_767;

/// Quotes an argument unconditionally.
///
/// `std::process::Command` only quotes arguments containing spaces, but Git Bash expands
/// wildcards in unquoted arguments, so `a[1].txt` could arrive as a different file.
pub fn quote(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                // Backslashes before a quote must be doubled, and the quote escaped.
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', backslashes));
    out.push('"');
    out
}

#[derive(Debug, PartialEq, Eq)]
pub struct TooLong;

impl fmt::Display for TooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "Too many files are selected: Windows limits a command line to 32,767 characters. \
             Select fewer files, or select their folder instead.",
        )
    }
}

/// Quotes every argument, checking that the whole command line will fit.
pub fn quote_all(program: &str, args: &[String]) -> Result<Vec<String>, TooLong> {
    let quoted: Vec<String> = args.iter().map(|a| quote(a)).collect();
    let length = |s: &str| s.encode_utf16().count();
    let total = length(&quote(program)) + quoted.iter().map(|a| 1 + length(a)).sum::<usize>();
    // A margin is left because Git's bash.exe relaunches with a slightly longer path.
    if total + 256 > MAX_COMMAND_LINE {
        return Err(TooLong);
    }
    Ok(quoted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_quotes() {
        for plain in ["a", "a b", "a[1].txt", "a&b", "it's", "日本", ""] {
            assert_eq!(quote(plain), format!("\"{plain}\""));
        }
    }

    #[test]
    fn escapes_backslashes_and_quotes() {
        assert_eq!(quote(r"C:\dir\f"), r#""C:\dir\f""#);
        assert_eq!(quote(r"C:\"), r#""C:\\""#);
        assert_eq!(quote(r"\\server\share\"), r#""\\server\share\\""#);
        assert_eq!(quote(r#"a"b"#), r#""a\"b""#);
        assert_eq!(quote(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn rejects_overlong_command_lines() {
        assert!(quote_all("p", &["x".repeat(30_000)]).is_ok());
        assert_eq!(quote_all("p", &vec!["x".repeat(100); 400]), Err(TooLong));
    }
}
