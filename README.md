# Scriptify

Run your own scripts on files and folders from the right-click menu of Windows Explorer or macOS Finder.

## Install

### Windows

Download the MSI for your machine (`x64` or `arm64`) from the Releases page. It installs for the current user, without an administrator prompt, and needs [Git for Windows](https://gitforwindows.org/) to run bash scripts. The MSI is unsigned, so Windows may show a SmartScreen warning.

On Windows 11 the menu is under **Show more options** (or Shift+F10).

### macOS

Download the `.pkg` from the Releases page. It needs Apple silicon and macOS 11 or later. It isn't notarised, so macOS blocks it at first: try to open it, then go to **System Settings > Privacy & Security** and choose **Open Anyway**.

If **Scriptify** isn't in Finder's right-click menu, open the Scriptify app, which turns the extension on, or turn it on yourself in System Settings. Each other user of the Mac needs to do this too. The menu may not appear in folders managed by cloud storage such as iCloud Drive or Dropbox.

To uninstall, leaving your scripts in place:

```
sudo /Applications/Scriptify.app/Contents/Resources/uninstall.sh
```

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
| `TOOLTIP` | Help text; the menu may not display it | None |
| `SHOW_WINDOW` | Run in a visible terminal | `true` |

Tags can follow `#`, `//` or `--`, within the first 8 KB. A file needs a `#!` line or a `TITLE` to be listed. There are more scripts in [`examples`](examples).

To group scripts into submenus, put them in folders. Folders with no scripts in them are left out, as are hidden folders and any more than five deep.

## How scripts run

- **Arguments:** the script runs once, with each selected path as an argument. Use `"$@"`, with the quotes, to handle spaces.
- **Path style on Windows:** bash and other Git for Windows programs get `C:/dir/file`; everything else gets `C:\dir\file`.
- **Working directory:** the folder containing the selection. If you click a folder's background, that folder is both the argument and the working directory.
- **Visible scripts:** the terminal closes on success, and stays open if the exit code is not 0.
- **Hidden scripts:** output goes to `%LOCALAPPDATA%\Scriptify\logs`, or `~/Library/Logs/Scriptify` on macOS, and failure shows a message.

### Choosing the interpreter on Windows

The `#!` line is honoured, so `#!/usr/bin/env python3` works. The program is looked for on `PATH`, then in Git for Windows. With no `#!` line, or with `bash` or `sh`, `C:\Program Files\Git\bin\bash.exe` is used; set the `SCRIPTIFY_BASH` environment variable to use another. Windows PowerShell only accepts scripts named `.ps1`.

### On macOS

The `#!` line is honoured, and scripts need not be executable. With no `#!` line, `/bin/bash` is used. Visible scripts open in whichever app opens `.command` files, normally Terminal. Hidden scripts get the `PATH` of your login shell.

## Development

| Path | Purpose |
|---|---|
| `crates/scriptify-core` | Finds scripts, reads tags, chooses interpreters |
| `crates/scriptify-run` | Runs a script on a selection |
| `crates/scriptify-shell-win` | Explorer menu |
| `crates/scriptify-finder-mac` | Finder menu, and the agent that acts for it outside the sandbox |
| `installer` | WiX project for the MSI |
| `installer/macos` | Package for macOS |

```
cargo test
cargo build --release && dotnet build installer -c Release -p:Platform=x64   # on Windows
installer/macos/build-pkg.sh   # on a Mac
```

To release, run `scripts/make-release`. It tags `main` with the next patch version, and the tag makes GitHub Actions build the installers and publish a release. For a new major or minor version, push a tag such as `v1.2.0` yourself. Explorer keeps the DLL loaded, so upgrading may ask to restart it.

A new file manager integration needs to list the scripts (`scriptify-run list --json`, where an item with `entries` is a submenu), write the selected paths to a file separated by NULs, and call `scriptify-run --script <path> --selection <file>`.
