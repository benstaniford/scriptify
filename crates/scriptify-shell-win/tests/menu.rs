//! Builds the menu through COM, as Explorer would.
#![cfg(windows)]

use scriptify_shell::{DllGetClassObject, CLSID_BACKGROUND, CLSID_ITEMS};
use std::fs;
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, S_FALSE};
use windows::Win32::System::Com::{CoTaskMemFree, IClassFactory};
use windows::Win32::UI::Shell::{IExplorerCommand, ECF_HASSUBCOMMANDS};
use windows_core::{Interface, GUID, PWSTR};

fn root(clsid: &GUID) -> IExplorerCommand {
    let mut factory = std::ptr::null_mut();
    unsafe {
        DllGetClassObject(clsid, &IClassFactory::IID, &mut factory)
            .ok()
            .unwrap();
        IClassFactory::from_raw(factory)
            .CreateInstance(None)
            .unwrap()
    }
}

fn take(s: PWSTR) -> String {
    unsafe {
        let text = s.to_string().unwrap();
        CoTaskMemFree(Some(s.0 as *const _));
        text
    }
}

/// Each submenu item's title and tooltip.
fn menu(command: &IExplorerCommand) -> Vec<(String, Option<String>)> {
    let describe = |command: &IExplorerCommand| unsafe {
        (
            take(command.GetTitle(None).unwrap()),
            command.GetToolTip(None).ok().map(take),
        )
    };
    submenu(command).iter().map(describe).collect()
}

fn submenu(command: &IExplorerCommand) -> Vec<IExplorerCommand> {
    let mut items = Vec::new();
    unsafe {
        let list = command.EnumSubCommands().unwrap();
        loop {
            let (mut next, mut fetched) = ([None], 0);
            let result = list.Next(&mut next, Some(&mut fetched));
            let Some(command) = next[0].take() else {
                assert_eq!((result, fetched), (S_FALSE, 0));
                return items;
            };
            items.push(command);
        }
    }
}

// One test, because it changes an environment variable.
#[test]
fn menu_follows_the_scripts_folder() {
    let home = std::env::temp_dir().join(format!("scriptify-menu-{}", std::process::id()));
    let scripts = home.join("scriptify");
    std::env::set_var("USERPROFILE", &home);

    let root_command = root(&CLSID_ITEMS);
    assert_eq!(
        take(unsafe { root_command.GetTitle(None).unwrap() }),
        "Scriptify"
    );
    let empty = [("Open scripts folder".to_owned(), None)];
    assert_eq!(menu(&root_command), empty);

    // The same object notices scripts coming and going.
    fs::create_dir_all(&scripts).unwrap();
    fs::write(scripts.join("b.sh"), "# TITLE: Beta\n# TOOLTIP: Tip\n").unwrap();
    fs::write(scripts.join("a.sh"), "# TITLE: Alpha\n").unwrap();
    let expected = [
        ("Alpha".to_owned(), None),
        ("Beta".to_owned(), Some("Tip".to_owned())),
    ];
    assert_eq!(menu(&root_command), expected);
    assert_eq!(menu(&root(&CLSID_BACKGROUND)), expected);

    // Folders become submenus.
    fs::create_dir_all(scripts.join("outer/inner")).unwrap();
    fs::create_dir_all(scripts.join("empty")).unwrap();
    fs::write(scripts.join("outer/inner/c.sh"), "# TITLE: Gamma\n").unwrap();
    let items = submenu(&root_command);
    let outer = [("outer".to_owned(), None)];
    assert_eq!(menu(&root_command), [&outer[..], &expected[..]].concat());
    let has_submenu =
        |c: &IExplorerCommand| unsafe { c.GetFlags() } == Ok(ECF_HASSUBCOMMANDS.0 as u32);
    assert!(has_submenu(&items[0]) && !has_submenu(&items[1]));
    assert!(unsafe { items[1].EnumSubCommands() }.is_err());
    assert_eq!(menu(&items[0]), [("inner".to_owned(), None)]);
    let inner = &submenu(&items[0])[0];
    assert!(has_submenu(inner));
    assert_eq!(menu(inner), [("Gamma".to_owned(), None)]);

    fs::remove_dir_all(&home).unwrap();
    assert_eq!(menu(&root_command), empty);
}

#[test]
fn unknown_class_is_refused() {
    let mut object = std::ptr::null_mut();
    let result = unsafe { DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut object) };
    assert_eq!(result, CLASS_E_CLASSNOTAVAILABLE);
    assert!(object.is_null());
}
