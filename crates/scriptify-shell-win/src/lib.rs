//! Explorer context menu. Loaded into Explorer, so it does as little as possible: it lists the
//! scripts, and passes the selection to `scriptify-run.exe`, which must be in the same folder.
#![cfg(windows)]
#![allow(non_snake_case)]

mod commands;
mod launch;

use commands::RootCommand;
use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, E_UNEXPECTED, S_FALSE,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::Shell::IExplorerCommand;
use windows_core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT};

/// For selected files, folders and drives. Must match `installer/Package.wxs`.
pub const CLSID_ITEMS: GUID = GUID::from_u128(0xc59fbaef_c514_401d_aa35_7b0eda5d5833);
/// For the empty space in a folder. Must match `installer/Package.wxs`.
pub const CLSID_BACKGROUND: GUID = GUID::from_u128(0xfc01520f_ea6c_45d4_8be6_e0747490c2db);

/// Turns a panic into an error. A panic leaving a COM method would abort Explorer.
pub(crate) fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

#[implement(IClassFactory)]
struct Factory {
    background: bool,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        riid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        guard(|| {
            if object.is_null() || riid.is_null() {
                return Err(E_POINTER.into());
            }
            unsafe { *object = std::ptr::null_mut() };
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let command: IExplorerCommand = RootCommand {
                background: self.background,
                site: Rc::new(RefCell::new(None)),
            }
            .into();
            unsafe { command.query(riid, object).ok() }
        })
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// # Safety
/// Called by COM, which supplies valid pointers.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    riid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    guard(|| {
        if clsid.is_null() || riid.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        *object = std::ptr::null_mut();
        let background = match *clsid {
            CLSID_ITEMS => false,
            CLSID_BACKGROUND => true,
            _ => return Err(CLASS_E_CLASSNOTAVAILABLE.into()),
        };
        let factory: IClassFactory = Factory { background }.into();
        factory.query(riid, object).ok()
    })
    .into()
}

/// The DLL stays loaded until Explorer exits, which avoids having to count live objects.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
