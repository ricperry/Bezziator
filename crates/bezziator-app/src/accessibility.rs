// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional GTK 4.14 announcement API, retaining the GTK 4.12 application ABI.
use super::*;
use std::{ffi::CString, sync::OnceLock};
pub(super) fn announce(canvas: &gtk::DrawingArea, message: &str) -> bool {
    static SYMBOL: OnceLock<usize> = OnceLock::new();
    // GTK is already loaded for the lifetime of the application. Resolve the
    // newer symbol dynamically rather than introducing a GTK 4.14 link requirement.
    let address = *SYMBOL.get_or_init(|| unsafe {
        libc::dlsym(libc::RTLD_DEFAULT, c"gtk_accessible_announce".as_ptr()) as usize
    });
    if address == 0 {
        return false;
    }
    let Ok(message) = CString::new(message) else {
        return false;
    };
    type Announce =
        unsafe extern "C" fn(*mut gtk::ffi::GtkAccessible, *const libc::c_char, libc::c_int);
    // Signature and enum value (MEDIUM = 1) are the stable GTK C API.
    unsafe {
        let announce: Announce = std::mem::transmute(address);
        announce(
            canvas.upcast_ref::<gtk::Accessible>().as_ptr(),
            message.as_ptr(),
            1,
        );
    }
    true
}
