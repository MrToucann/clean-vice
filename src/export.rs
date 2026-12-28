//! What other mods may ask of Clean Vice, without linking to it.

use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

static HUD_HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn set_hud_hidden(hidden: bool) {
    HUD_HIDDEN.store(hidden, Ordering::Relaxed);
}

/// 1 while Clean Vice hides the game HUD.
#[unsafe(no_mangle)]
pub extern "C" fn clean_vice_is_hud_hidden() -> u8 {
    u8::from(HUD_HIDDEN.load(Ordering::Relaxed))
}

#[repr(C)]
struct DlInfo {
    fname: *const c_char,
    fbase: *mut c_void,
    sname: *const c_char,
    saddr: *mut c_void,
}

unsafe extern "C" {
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
}

const RTLD_NOW: c_int = 0x2;
const RTLD_NOLOAD: c_int = 0x4;
const RTLD_GLOBAL: c_int = 0x100;

/// PengVIn loads mods `RTLD_LOCAL`, which hides their symbols from `dlsym(RTLD_DEFAULT)`.
/// Reopens this already loaded library as global. The handle is kept for good.
pub fn make_global() -> bool {
    let mut info = DlInfo {
        fname: std::ptr::null(),
        fbase: std::ptr::null_mut(),
        sname: std::ptr::null(),
        saddr: std::ptr::null_mut(),
    };
    let here = clean_vice_is_hud_hidden as *const c_void;
    // SAFETY: `here` is an address in this library and `info` is writable.
    if unsafe { dladdr(here, &mut info) } == 0 || info.fname.is_null() {
        return false;
    }
    // SAFETY: `fname` is the loader's NUL-terminated name of this library; NOLOAD
    // never maps a new one.
    !unsafe { dlopen(info.fname, RTLD_NOW | RTLD_NOLOAD | RTLD_GLOBAL) }.is_null()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_follows_the_flag() {
        set_hud_hidden(true);
        assert_eq!(clean_vice_is_hud_hidden(), 1);
        set_hud_hidden(false);
        assert_eq!(clean_vice_is_hud_hidden(), 0);
    }
}
