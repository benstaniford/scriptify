# Scriptify

Run your own scripts on files and folders from the right-click menu. Windows Explorer is supported; macOS Finder is planned.

## Install

Download the MSI for your machine (`x64` or `arm64`) from the Releases page. It installs for the current user, without an administrator prompt, and needs [Git for Windows](https://gitforwindows.org/) to run bash scripts. The MSI is unsigned, so Windows may show a SmartScreen warning.

On Windows 11 the menu is under **Show more options** (or Shift+F10).

## Add a script

Put it in `%USERPROFILE%\scriptify` (`~/scriptify` on other systems). It appears the next time you open the menu.

```bash
#!/bin/bash
# TITLE: List selected files
# TOOLTIP: Show the size and details of each selected item
# SHOW_WINDOW: true

for item in "$@"; do
    ls -ldh -- "$item"
done
read -rp "Press Enter to close. "
```

| Tag | Meaning | Default |
|---|---|---|
| `TITLE` | Text in the menu | File name without extension |
| `TOOLTIP` | Help text; Explorer's classic menu may not display it | None |
| `SHOW_WINDOW` | Run in a visible terminal | `true` |

Tags can follow `#`, `//` or `--`, within the first 8 KB. A file needs a `#!` line or a `TITLE` to be listed. There are more scripts in [`examples`](examples).

## How scripts run

- **Arguments:** the script runs once, with each selected path as an argument. Use `"$@"`, with the quotes, to handle spaces.
- **Path style on Windows:** bash and other Git for Windows programs get `C:/dir/file`; everything else gets `C:\dir\file`.
- **Working directory:** the folder containing the selection. If you click a folder's background, that folder is both the argument and the working directory.
- **Visible scripts:** the terminal closes on success, and stays open if the exit code is not 0.
- **Hidden scripts:** output goes to `%LOCALAPPDATA%\Scriptify\logs`, and failure shows a message.

### Choosing the interpreter on Windows

The `#!` line is honoured, so `#!/usr/bin/env python3` works. The program is looked for on `PATH`, then in Git for Windows. With no `#!` line, or with `bash` or `sh`, `C:\Program Files\Git\bin\bash.exe` is used; set the `SCRIPTIFY_BASH` environment variable to use another. Windows PowerShell only accepts scripts named `.ps1`.

## Development

| Path | Purpose |
|---|---|
| `crates/scriptify-core` | Finds scripts, reads tags, chooses interpreters |
| `crates/scriptify-run` | Runs a script on a selection |
| `crates/scriptify-shell-win` | Explorer menu |
| `installer` | WiX project for the MSI |

```
cargo test
cargo build --release && dotnet build installer -c Release -p:Platform=x64   # on Windows
```

To release, run `scripts/make-release`. It tags `main` with the next patch version, and the tag makes GitHub Actions build both MSIs and publish a release. For a new major or minor version, push a tag such as `v1.2.0` yourself. Explorer keeps the DLL loaded, so upgrading may ask to restart it.

A new file manager integration needs to list the scripts (`scriptify-run list --json`), write the selected paths to a file separated by NULs, and call `scriptify-run --script <path> --selection <file>`.
