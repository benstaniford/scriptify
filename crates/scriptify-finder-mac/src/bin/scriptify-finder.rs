//! The Finder extension: shows the menu, and passes on what is chosen.

#[cfg(target_os = "macos")]
mod extension {
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::{AnyObject, NSObjectProtocol};
    use objc2::{define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker};
    use objc2_app_kit::{NSMenu, NSMenuItem};
    use objc2_finder_sync::{
        FIFinderSync, FIFinderSyncController, FIFinderSyncProtocol, FIMenuKind,
    };
    use objc2_foundation::{NSSet, NSString, NSURL};
    use scriptify_finder::{port, MenuEntry, MenuScript, Request};
    use std::ffi::{c_char, c_int};
    use std::sync::Mutex;

    #[link(name = "Foundation", kind = "framework")]
    extern "C" {
        fn NSExtensionMain(argc: c_int, argv: *mut *mut c_char) -> c_int;
    }

    extern "C" {
        fn _NSGetArgc() -> *mut c_int;
        fn _NSGetArgv() -> *mut *mut *mut c_char;
    }

    pub fn main() -> i32 {
        // Register the class, which Info.plist names as the principal class.
        let _ = FinderSync::class();
        unsafe { NSExtensionMain(*_NSGetArgc(), *_NSGetArgv()) }
    }

    /// The menu last shown. Finder recreates menu items in its own process and hands back little
    /// more than their tags, which are indexes into `scripts`.
    pub struct Shown {
        kind: FIMenuKind,
        scripts: Vec<MenuScript>,
    }

    define_class!(
        #[unsafe(super(FIFinderSync))]
        #[name = "ScriptifyFinderSync"]
        #[ivars = Mutex<Shown>]
        pub struct FinderSync;

        impl FinderSync {
            #[unsafe(method_id(init))]
            fn init(this: Allocated<Self>) -> Retained<Self> {
                let this = this.set_ivars(Mutex::new(Shown {
                    kind: FIMenuKind::ContextualMenuForItems,
                    scripts: Vec::new(),
                }));
                let this: Retained<Self> = unsafe { msg_send![super(this), init] };
                let everywhere = NSURL::fileURLWithPath(&NSString::from_str("/"));
                unsafe {
                    FIFinderSyncController::defaultController()
                        .setDirectoryURLs(Some(&NSSet::from_retained_slice(&[everywhere])));
                }
                this
            }

            #[unsafe(method(runScript:))]
            fn run_script(&self, item: &NSMenuItem) {
                self.run(item.tag());
            }

            #[unsafe(method(openFolder:))]
            fn open_folder(&self, _item: Option<&AnyObject>) {
                send(&Request::OpenFolder);
            }
        }

        unsafe impl NSObjectProtocol for FinderSync {}

        unsafe impl FIFinderSyncProtocol for FinderSync {
            #[unsafe(method_id(menuForMenuKind:))]
            fn menu(&self, kind: FIMenuKind) -> Option<Retained<NSMenu>> {
                self.build_menu(kind)
            }
        }
    );

    impl FinderSync {
        fn build_menu(&self, kind: FIMenuKind) -> Option<Retained<NSMenu>> {
            let mtm = MainThreadMarker::new()?;
            let submenu = NSMenu::new(mtm);
            match port::send(&Request::List) {
                Ok(entries) => {
                    let mut scripts = Vec::new();
                    add_entries(&submenu, entries, &mut scripts, mtm);
                    if scripts.is_empty() {
                        let item = add_item(&submenu, "Open scripts folder", mtm);
                        unsafe { item.setAction(Some(sel!(openFolder:))) };
                    }
                    *self.ivars().lock().unwrap() = Shown { kind, scripts };
                }
                Err(error) => {
                    eprintln!("scriptify: {error}");
                    add_item(&submenu, "Scriptify is not running", mtm).setEnabled(false);
                }
            }
            let menu = NSMenu::new(mtm);
            add_item(&menu, "Scriptify", mtm).setSubmenu(Some(&submenu));
            Some(menu)
        }

        fn run(&self, tag: isize) {
            let shown = self.ivars().lock().unwrap();
            let Some(script) = usize::try_from(tag).ok().and_then(|t| shown.scripts.get(t)) else {
                return;
            };
            let controller = unsafe { FIFinderSyncController::defaultController() };
            let path = |url: &NSURL| url.path().map(|p| p.to_string());
            // Only a click on items concerns the selection: a click on the background or the
            // sidebar can leave unrelated items selected.
            let mut paths = Vec::new();
            if shown.kind == FIMenuKind::ContextualMenuForItems {
                let urls = unsafe { controller.selectedItemURLs() };
                paths.extend(urls.iter().flat_map(|u| u.iter()).filter_map(|u| path(&u)));
            }
            if paths.is_empty() {
                let url = unsafe { controller.targetedURL() };
                paths.extend(url.and_then(|u| path(&u)));
            }
            send(&Request::Run {
                script: script.path.clone(),
                paths,
                background: shown.kind == FIMenuKind::ContextualMenuForContainer,
            });
        }
    }

    /// Fills a menu and its submenus, adding to `scripts` each script that they show.
    fn add_entries(
        menu: &NSMenu,
        entries: Vec<MenuEntry>,
        scripts: &mut Vec<MenuScript>,
        mtm: MainThreadMarker,
    ) {
        for entry in entries {
            match entry {
                MenuEntry::Folder { title, entries } => {
                    let submenu = NSMenu::new(mtm);
                    add_entries(&submenu, entries, scripts, mtm);
                    add_item(menu, &title, mtm).setSubmenu(Some(&submenu));
                }
                MenuEntry::Script(script) => {
                    let item = add_item(menu, &script.title, mtm);
                    item.setTag(scripts.len() as isize);
                    unsafe { item.setAction(Some(sel!(runScript:))) };
                    let tooltip = script.tooltip.as_deref().map(NSString::from_str);
                    item.setToolTip(tooltip.as_deref());
                    scripts.push(script);
                }
            }
        }
    }

    fn add_item(menu: &NSMenu, title: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(title));
        menu.addItem(&item);
        item
    }

    fn send(request: &Request) {
        if let Err(error) = port::send(request) {
            eprintln!("scriptify: {error}");
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(extension::main());
}

#[cfg(not(target_os = "macos"))]
fn main() {}
