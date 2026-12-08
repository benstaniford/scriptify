//! The "Scriptify" menu item and its submenus.

use crate::{guard, launch};
use scriptify_core::script::{self, Entry, Folder, Script};
use scriptify_core::scripts_dir;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IServiceProvider};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl,
    IFolderView, IShellItem, IShellItemArray, SHStrDupW, ECF_DEFAULT, ECF_HASSUBCOMMANDS,
    ECS_ENABLED, SIGDN_FILESYSPATH,
};
use windows_core::{
    implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT, HSTRING, PWSTR,
};

const SID_SFOLDER_VIEW: GUID = GUID::from_u128(0xcde725b0_ccc9_4519_917e_325d72fab4ce);

/// The Explorer window, shared with the submenus. Explorer clears it when it has finished.
/// `Rc` is safe because the class is registered as apartment-threaded.
type Site = Rc<RefCell<Option<IUnknown>>>;

#[implement(IExplorerCommand, IObjectWithSite)]
pub struct RootCommand {
    pub background: bool,
    pub site: Site,
}

impl IExplorerCommand_Impl for RootCommand_Impl {
    fn GetTitle(&self, _: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        guard(|| com_string("Scriptify"))
    }

    fn GetIcon(&self, _: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetToolTip(&self, _: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(&self, _: Ref<'_, IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }

    fn Invoke(&self, _: Ref<'_, IShellItemArray>, _: Ref<'_, IBindCtx>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_HASSUBCOMMANDS.0 as u32)
    }

    /// Reads the scripts folder afresh, so that changes show the next time the menu opens.
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        guard(|| {
            let entries = scripts_dir()
                .and_then(|dir| script::scan(&dir).ok())
                .unwrap_or_default();
            let mut actions: Vec<Action> = entries.into_iter().map(Action::from).collect();
            if actions.is_empty() {
                actions.push(Action::OpenFolder);
            }
            Ok(command_list(actions, self.background, &self.site))
        })
    }
}

fn command_list(actions: Vec<Action>, background: bool, site: &Site) -> IEnumExplorerCommand {
    let commands: Vec<IExplorerCommand> = actions
        .into_iter()
        .map(|action| {
            SubCommand {
                action,
                background,
                site: site.clone(),
            }
            .into()
        })
        .collect();
    CommandList {
        commands: commands.into(),
        next: Cell::new(0),
    }
    .into()
}

impl IObjectWithSite_Impl for RootCommand_Impl {
    fn SetSite(&self, site: Ref<'_, IUnknown>) -> Result<()> {
        guard(|| {
            // The old site is dropped after the borrow ends, in case releasing it calls back.
            let _old = self.site.replace(site.cloned());
            Ok(())
        })
    }

    fn GetSite(&self, riid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        guard(|| {
            if riid.is_null() || object.is_null() {
                return Err(E_POINTER.into());
            }
            unsafe { *object = std::ptr::null_mut() };
            let site = self.site.borrow().clone().ok_or(E_FAIL)?;
            unsafe { site.query(riid, object).ok() }
        })
    }
}

enum Action {
    Run(Script),
    Submenu(Folder),
    OpenFolder,
}

impl From<Entry> for Action {
    fn from(entry: Entry) -> Self {
        match entry {
            Entry::Script(script) => Action::Run(script),
            Entry::Folder(folder) => Action::Submenu(folder),
        }
    }
}

#[implement(IExplorerCommand)]
struct SubCommand {
    action: Action,
    background: bool,
    site: Site,
}

impl SubCommand {
    fn selection(&self, items: Option<&IShellItemArray>) -> Vec<PathBuf> {
        let paths = items.map(item_paths).unwrap_or_default();
        if paths.is_empty() && self.background {
            return self.current_folder().into_iter().collect();
        }
        paths
    }

    /// The folder being viewed. Background clicks do not always come with a selection.
    fn current_folder(&self) -> Option<PathBuf> {
        let site = self.site.borrow().clone()?;
        unsafe {
            let services: IServiceProvider = site.cast().ok()?;
            let view: IFolderView = services.QueryService(&SID_SFOLDER_VIEW).ok()?;
            item_path(&view.GetFolder::<IShellItem>().ok()?)
        }
    }
}

impl IExplorerCommand_Impl for SubCommand_Impl {
    fn GetTitle(&self, _: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        guard(|| match &self.action {
            Action::Run(script) => com_string(&script.title),
            Action::Submenu(folder) => com_string(&folder.title),
            Action::OpenFolder => com_string("Open scripts folder"),
        })
    }

    fn GetIcon(&self, _: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetToolTip(&self, _: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        guard(|| match &self.action {
            Action::Run(Script {
                tooltip: Some(tooltip),
                ..
            }) => com_string(tooltip),
            _ => Err(E_NOTIMPL.into()),
        })
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(&self, _: Ref<'_, IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }

    fn Invoke(&self, items: Ref<'_, IShellItemArray>, _: Ref<'_, IBindCtx>) -> Result<()> {
        guard(|| {
            match &self.action {
                Action::Run(script) => {
                    let paths = self.selection(items.as_ref());
                    launch::run(&script.path, &paths, self.background)
                }
                Action::Submenu(_) => return Err(E_NOTIMPL.into()),
                Action::OpenFolder => launch::open_folder(),
            }
            .map_err(Into::into)
        })
    }

    fn GetFlags(&self) -> Result<u32> {
        let flags = match &self.action {
            Action::Submenu(_) => ECF_HASSUBCOMMANDS,
            _ => ECF_DEFAULT,
        };
        Ok(flags.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        guard(|| match &self.action {
            Action::Submenu(folder) => {
                let actions = folder.entries.iter().cloned().map(Action::from).collect();
                Ok(command_list(actions, self.background, &self.site))
            }
            _ => Err(E_NOTIMPL.into()),
        })
    }
}

#[implement(IEnumExplorerCommand)]
struct CommandList {
    commands: Rc<[IExplorerCommand]>,
    next: Cell<usize>,
}

impl IEnumExplorerCommand_Impl for CommandList_Impl {
    fn Next(&self, count: u32, out: *mut Option<IExplorerCommand>, fetched: *mut u32) -> HRESULT {
        if out.is_null() {
            return E_POINTER;
        }
        let remaining = &self.commands[self.next.get()..];
        let taken = remaining.len().min(count as usize);
        for (i, command) in remaining[..taken].iter().enumerate() {
            // `write` because the caller's array is uninitialised and must not be dropped.
            unsafe { out.add(i).write(Some(command.clone())) };
        }
        self.next.set(self.next.get() + taken);
        if !fetched.is_null() {
            unsafe { *fetched = taken as u32 };
        }
        if taken == count as usize {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, count: u32) -> Result<()> {
        let next = self.next.get().saturating_add(count as usize);
        self.next.set(next.min(self.commands.len()));
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.next.set(0);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        Ok(CommandList {
            commands: self.commands.clone(),
            next: self.next.clone(),
        }
        .into())
    }
}

/// Items that are not files or folders, such as Control Panel, are left out.
fn item_paths(items: &IShellItemArray) -> Vec<PathBuf> {
    unsafe {
        let count = items.GetCount().unwrap_or(0);
        (0..count)
            .filter_map(|i| item_path(&items.GetItemAt(i).ok()?))
            .collect()
    }
}

fn item_path(item: &IShellItem) -> Option<PathBuf> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_hstring().to_os_string().into();
        CoTaskMemFree(Some(name.0 as *const c_void));
        Some(path)
    }
}

/// A string that the caller frees with `CoTaskMemFree`.
fn com_string(s: &str) -> Result<PWSTR> {
    unsafe { SHStrDupW(&HSTRING::from(s)) }
}
