//! A progress bar on the launcher icon, through the Unity launcher API.
//!
//! The state goes out as an `Update` signal on the session bus. Ubuntu's dock, Dash to Dock and KDE
//! Plasma draw it on the icon of the desktop entry it names, and clear it when the sender leaves
//! the bus. Other desktops ignore the signal.

use std::cell::OnceCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr;

/// The desktop entry the packages install.
const APP: &CStr = c"application://stemd.desktop";

const PATH: &CStr = c"/dev/ntsr/stemd";
const INTERFACE: &CStr = c"com.canonical.Unity.LauncherEntry";
const SIGNAL: &CStr = c"Update";

const DBUS_BUS_SESSION: c_int = 0;

// D-Bus type codes.
const ARRAY: c_int = b'a' as c_int;
const DICT_ENTRY: c_int = b'e' as c_int;
const STRING: c_int = b's' as c_int;
const VARIANT: c_int = b'v' as c_int;

/// `DBusMessageIter`, oversized: libdbus uses 72 bytes on 64-bit hosts.
#[repr(C, align(8))]
struct Iter([u8; 128]);

impl Iter {
    const fn new() -> Self {
        Self([0; 128])
    }
}

#[link(name = "dbus-1")]
unsafe extern "C" {
    fn dbus_bus_get_private(bus: c_int, error: *mut c_void) -> *mut c_void;
    fn dbus_connection_set_exit_on_disconnect(connection: *mut c_void, exit: u32);
    fn dbus_connection_send(connection: *mut c_void, message: *mut c_void, serial: *mut u32)
    -> u32;
    fn dbus_connection_flush(connection: *mut c_void);
    fn dbus_message_new_signal(
        path: *const c_char,
        interface: *const c_char,
        name: *const c_char,
    ) -> *mut c_void;
    fn dbus_message_unref(message: *mut c_void);
    fn dbus_message_iter_init_append(message: *mut c_void, iter: *mut Iter);
    fn dbus_message_iter_append_basic(iter: *mut Iter, kind: c_int, value: *const c_void) -> u32;
    fn dbus_message_iter_open_container(
        iter: *mut Iter,
        kind: c_int,
        signature: *const c_char,
        inner: *mut Iter,
    ) -> u32;
    fn dbus_message_iter_close_container(iter: *mut Iter, inner: *mut Iter) -> u32;
}

/// A connection to the session bus, open until the process exits.
struct Bus(*mut c_void);

impl Bus {
    /// `None` without a session bus.
    fn open() -> Option<Self> {
        // SAFETY: a null error pointer is allowed. libdbus ends the process when a bus connection
        // closes, unless told otherwise.
        let connection = unsafe {
            let connection = dbus_bus_get_private(DBUS_BUS_SESSION, ptr::null_mut());
            if !connection.is_null() {
                dbus_connection_set_exit_on_disconnect(connection, 0);
            }
            connection
        };
        if connection.is_null() {
            tracing::debug!("no launcher progress: no session bus");
            return None;
        }
        Some(Self(connection))
    }

    /// Send `percent`, or a hidden bar when it is `None`.
    fn send(&self, percent: Option<u8>) {
        let app = APP.as_ptr();
        let progress = f64::from(percent.unwrap_or(0)) / 100.0;
        let visible = u32::from(percent.is_some());
        // SAFETY: every pointer outlives the call it is passed to, and each value has the type its
        // signature names.
        unsafe {
            let message =
                dbus_message_new_signal(PATH.as_ptr(), INTERFACE.as_ptr(), SIGNAL.as_ptr());
            if message.is_null() {
                return;
            }
            let (mut body, mut properties) = (Iter::new(), Iter::new());
            dbus_message_iter_init_append(message, &mut body);
            dbus_message_iter_append_basic(&mut body, STRING, (&raw const app).cast());
            dbus_message_iter_open_container(&mut body, ARRAY, c"{sv}".as_ptr(), &mut properties);
            append(
                &mut properties,
                c"progress",
                c"d",
                (&raw const progress).cast(),
            );
            append(
                &mut properties,
                c"progress-visible",
                c"b",
                (&raw const visible).cast(),
            );
            dbus_message_iter_close_container(&mut body, &mut properties);
            dbus_connection_send(self.0, message, ptr::null_mut());
            dbus_connection_flush(self.0);
            dbus_message_unref(message);
        }
    }
}

/// Append one entry to an `a{sv}` array.
///
/// # Safety
///
/// `value` points to a value of the basic type `signature` names.
unsafe fn append(properties: &mut Iter, key: &CStr, signature: &CStr, value: *const c_void) {
    let kind = c_int::from(signature.to_bytes()[0]);
    let key = key.as_ptr();
    let (mut entry, mut variant) = (Iter::new(), Iter::new());
    // SAFETY: the iterators are live and closed in reverse order; the caller vouches for `value`.
    unsafe {
        dbus_message_iter_open_container(properties, DICT_ENTRY, ptr::null(), &mut entry);
        dbus_message_iter_append_basic(&mut entry, STRING, (&raw const key).cast());
        dbus_message_iter_open_container(&mut entry, VARIANT, signature.as_ptr(), &mut variant);
        dbus_message_iter_append_basic(&mut variant, kind, value);
        dbus_message_iter_close_container(&mut entry, &mut variant);
        dbus_message_iter_close_container(properties, &mut entry);
    }
}

/// The app's launcher icon.
#[derive(Default)]
pub struct Icon(OnceCell<Option<Bus>>);

impl Icon {
    /// Show `percent` on the icon, or no bar when it is `None`.
    pub fn set(&self, _frame: &eframe::Frame, percent: Option<u8>) {
        if let Some(bus) = self.0.get_or_init(Bus::open) {
            bus.send(percent);
        }
    }
}
