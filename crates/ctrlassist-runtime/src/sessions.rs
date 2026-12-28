//! The sessions of the daemon's user, as logind has them, for the host
//! report.
//!
//! logind gives a seat's pads to the user of the active session at the
//! seat, so which sessions a user has, and which is in front, says why a
//! node's ACL is there or isn't. They are read through systemd's login
//! library, which reads logind's own record and needs no D-Bus
//! connection, as the watch of a seat does.

#![expect(
    unsafe_code,
    reason = "systemd's login library is C; each call is one operation with its contract stated"
)]

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

use ctrlassist_protocol::rpc::HostSession;

#[link(name = "systemd")]
unsafe extern "C" {
    fn sd_uid_get_sessions(
        uid: c_uint,
        require_active: c_int,
        sessions: *mut *mut *mut c_char,
    ) -> c_int;
    fn sd_session_is_active(session: *const c_char) -> c_int;
    fn sd_session_is_remote(session: *const c_char) -> c_int;
    fn sd_session_get_seat(session: *const c_char, seat: *mut *mut c_char) -> c_int;
    fn sd_session_get_type(session: *const c_char, kind: *mut *mut c_char) -> c_int;
}

unsafe extern "C" {
    fn free(pointer: *mut c_void);
}

/// A string the login library allocated, freed when dropped.
struct Text(*mut c_char);

impl Text {
    fn as_c_str(&self) -> &CStr {
        // SAFETY: the pointer is a NUL-terminated string the library
        // allocated, which nothing else frees or writes while this
        // value lives.
        unsafe { CStr::from_ptr(self.0) }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: the string was allocated by the library with malloc
        // and is this value's alone, freed exactly once.
        unsafe { free(self.0.cast()) };
    }
}

/// Returns the ids of the sessions of the user `uid`, or none if logind
/// can't be asked.
fn ids(uid: u32) -> Vec<Text> {
    let mut list: *mut *mut c_char = std::ptr::null_mut();
    // SAFETY: the list is written only on success, which a result of
    // zero or more says, with an array of that many strings followed by
    // a null.
    let count = unsafe { sd_uid_get_sessions(uid, 0, &raw mut list) };
    if count < 0 || list.is_null() {
        return Vec::new();
    }
    let count = usize::try_from(count).unwrap_or(0);
    let ids = (0..count)
        .map(|at| {
            // SAFETY: the array holds `count` entries, and `at` is less.
            let entry = unsafe { list.add(at) };
            // SAFETY: the entry is inside the array and was written by
            // the library with a string that is now the caller's.
            Text(unsafe { entry.read() })
        })
        .collect();
    // SAFETY: the array itself was allocated by the library with malloc
    // and is the caller's to free; its strings are freed by `Text`.
    unsafe { free(list.cast()) };
    ids
}

/// Returns a string the library gives of `session` through `get`, or
/// none where it has none, as a session that is on no seat.
fn text_of(
    session: &Text,
    get: unsafe extern "C" fn(*const c_char, *mut *mut c_char) -> c_int,
) -> Option<String> {
    let mut text: *mut c_char = std::ptr::null_mut();
    // SAFETY: the session's id is a NUL-terminated string, and the text
    // is written only on success, which a result of zero or more says.
    let result = unsafe { get(session.as_c_str().as_ptr(), &raw mut text) };
    if result < 0 || text.is_null() {
        return None;
    }
    let text = Text(text);
    Some(text.as_c_str().to_string_lossy().into_owned())
}

/// Returns the sessions of the user `uid`, with no session's id. Empty
/// where logind can't be asked, as on a machine without it.
pub(crate) fn read(uid: u32) -> Vec<HostSession> {
    ids(uid)
        .iter()
        .map(|session| {
            let id = session.as_c_str().as_ptr();
            // SAFETY: the id is a NUL-terminated string that lives
            // through the call.
            let active = unsafe { sd_session_is_active(id) } > 0;
            // SAFETY: the id is a NUL-terminated string that lives
            // through the call.
            let remote = unsafe { sd_session_is_remote(id) } > 0;
            HostSession {
                active,
                seat: text_of(session, sd_session_get_seat).is_some(),
                remote,
                kind: text_of(session, sd_session_get_type),
            }
        })
        .collect()
}
