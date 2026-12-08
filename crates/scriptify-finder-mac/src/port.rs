//! A Mach port, carrying JSON.

use crate::{Reply, Request};
use objc2_core_foundation::{
    kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFData, CFMessagePort, CFRetained, CFRunLoop,
    CFString,
};
use std::ffi::c_void;
use std::ptr::{self, NonNull};

/// Also in the agent's launchd plist and the extension's entitlements.
const NAME: &str = "io.github.benstaniford.scriptify.agent";

/// Finder waits for the menu, so do not keep it long.
const TIMEOUT_SECONDS: f64 = 2.0;

pub fn send(request: &Request) -> Result<Reply, String> {
    let port = CFMessagePort::new_remote(None, Some(&CFString::from_static_str(NAME)))
        .ok_or("The Scriptify agent is not running.")?;
    let json = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    let mut reply: *const CFData = ptr::null();
    let status = unsafe {
        port.send_request(
            0,
            Some(&CFData::from_bytes(&json)),
            TIMEOUT_SECONDS,
            TIMEOUT_SECONDS,
            kCFRunLoopDefaultMode,
            &mut reply,
        )
    };
    // Follows the Create rule, so the reply is ours to release.
    let reply = NonNull::new(reply.cast_mut()).map(|r| unsafe { CFRetained::from_raw(r) });
    match reply {
        Some(reply) if status == 0 => {
            serde_json::from_slice(&reply.to_vec()).map_err(|e| e.to_string())
        }
        _ => Err(format!("The Scriptify agent did not reply ({status}).")),
    }
}

/// Answers requests for ever.
pub fn serve() -> Result<(), String> {
    let port = unsafe {
        CFMessagePort::new_local(
            None,
            Some(&CFString::from_static_str(NAME)),
            Some(receive),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
    .ok_or("Could not open the port. Is another agent running?")?;
    let source = CFMessagePort::new_run_loop_source(None, Some(&port), 0)
        .ok_or("Could not listen to the port.")?;
    let run_loop = CFRunLoop::current().ok_or("There is no run loop.")?;
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CFRunLoop::run();
    Ok(())
}

unsafe extern "C-unwind" fn receive(
    _: *mut CFMessagePort,
    _: i32,
    data: *const CFData,
    _: *mut c_void,
) -> *const CFData {
    let json = unsafe { data.as_ref() }.map_or(Vec::new(), CFData::to_vec);
    let result = serde_json::from_slice(&json)
        .map_err(|e| e.to_string().into())
        .and_then(crate::agent::handle)
        .and_then(|reply| Ok(serde_json::to_vec(&reply)?));
    match result {
        // The caller releases it.
        Ok(json) => CFRetained::into_raw(CFData::from_bytes(&json)).as_ptr(),
        Err(error) => {
            eprintln!("scriptify: {error}");
            ptr::null()
        }
    }
}
