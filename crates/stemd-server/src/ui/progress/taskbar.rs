//! The progress bar of the taskbar button, through `ITaskbarList3`.

use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_sys::Win32::UI::Shell::{TBPF_NOPROGRESS, TBPFLAG, TaskbarList as CLSID_TASKBAR_LIST};
use windows_sys::core::{GUID, HRESULT};

const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);

/// The `ITaskbarList3` vtable up to the last method used here. `windows-sys` declares no COM
/// interfaces.
#[repr(C)]
struct Vtable {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    _add_tab: usize,
    _delete_tab: usize,
    _activate_tab: usize,
    _set_active_alt: usize,
    _mark_fullscreen_window: usize,
    set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> HRESULT,
    set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, TBPFLAG) -> HRESULT,
}

/// An `ITaskbarList3`, released on drop.
struct TaskbarList(*mut *const Vtable);

impl TaskbarList {
    /// `None` when the taskbar list cannot be created.
    fn new() -> Option<Self> {
        let mut list = ptr::null_mut();
        // SAFETY: the out pointer is valid. winit has initialized COM on this thread for drag and
        // drop; without that the call fails.
        let created = unsafe {
            CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut list,
            )
        };
        if created < 0 || list.is_null() {
            tracing::debug!("no taskbar progress: {created:#x}");
            return None;
        }
        let list = Self(list.cast());
        // SAFETY: `HrInit` on a live object, required before any other method.
        let ready = unsafe { (list.vtable().init)(list.0.cast()) };
        if ready < 0 {
            tracing::debug!("no taskbar progress: {ready:#x}");
            return None;
        }
        Some(list)
    }

    fn vtable(&self) -> &Vtable {
        // SAFETY: a COM object starts with a pointer to its vtable, which lives as long as it does.
        unsafe { &**self.0 }
    }

    /// Show `percent` on the button of `window`, or no progress when it is `None`.
    fn set(&self, window: HWND, percent: Option<u8>) {
        let this = self.0.cast();
        // SAFETY: methods of a live object on the thread that made it. A stale window only makes
        // them fail.
        unsafe {
            match percent {
                Some(percent) => {
                    (self.vtable().set_progress_value)(this, window, u64::from(percent), 100)
                }
                None => (self.vtable().set_progress_state)(this, window, TBPF_NOPROGRESS),
            }
        };
    }
}

impl Drop for TaskbarList {
    fn drop(&mut self) {
        // SAFETY: gives back the one reference `CoCreateInstance` returned.
        unsafe { (self.vtable().release)(self.0.cast()) };
    }
}

/// The window's taskbar button.
#[derive(Default)]
pub struct Icon(OnceCell<Option<TaskbarList>>);

impl Icon {
    /// Show `percent` on the button, or no progress when it is `None`.
    pub fn set(&self, frame: &eframe::Frame, percent: Option<u8>) {
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(window) = handle.as_raw() else {
            return;
        };
        if let Some(list) = self.0.get_or_init(TaskbarList::new) {
            list.set(window.hwnd.get() as HWND, percent);
        }
    }
}
