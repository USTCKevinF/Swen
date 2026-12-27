// The tray process owns the preferences file. Subsequent launches may wake it,
// but must never write a second in-memory copy of settings or credential IDs.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0},
    System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE},
};

pub fn acquire() -> io::Result<Option<OwnedHandle>> {
    // Local names are scoped to this interactive Windows session. An auto-reset
    // event retains a launch that happens before the first window is ready.
    let name: Vec<_> = "Local\\com.swen-app.swen.activate\0"
        .encode_utf16()
        .collect();
    // SAFETY: name is NUL terminated and the default security descriptor is used.
    let raw = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let existing = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: CreateEventW returned a new owned handle in either case.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    if !existing {
        return Ok(Some(handle));
    }
    if unsafe { SetEvent(handle.as_raw_handle()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(None)
}

pub fn listen(event: OwnedHandle, app: tauri::AppHandle) -> io::Result<()> {
    std::thread::Builder::new()
        .name("swen-activate".into())
        .spawn(move || {
            // Only this thread owns the handle. Sleep until another launch.
            while unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                let handle = app.clone();
                let show = move || {
                    if crate::profiles::load_active_profile().is_ok_and(|b| !b.active.is_empty()) {
                        crate::windows::activate(&handle);
                    } else {
                        crate::windows::open_settings_window();
                    }
                };
                if app.run_on_main_thread(show).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}
