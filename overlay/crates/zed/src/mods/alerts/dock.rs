// AppKit is already linked by GPUI. Only called from a UI-thread App callback.
use std::ffi::{c_char, c_void};
type Object = *mut c_void;
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Object;
    fn sel_registerName(name: *const c_char) -> Object;
    fn objc_msgSend();
}
pub(super) fn set(active: bool) {
    // SAFETY: each dispatch uses its selector's Objective-C ABI. AppKit
    // retains the badge string, and nil removes it.
    unsafe {
        let get: unsafe extern "C" fn(Object, Object) -> Object =
            std::mem::transmute(objc_msgSend as *const ());
        let string: unsafe extern "C" fn(Object, Object, *const c_char) -> Object =
            std::mem::transmute(objc_msgSend as *const ());
        let set: unsafe extern "C" fn(Object, Object, Object) =
            std::mem::transmute(objc_msgSend as *const ());
        let app = get(
            objc_getClass(c"NSApplication".as_ptr()),
            sel_registerName(c"sharedApplication".as_ptr()),
        );
        let tile = get(app, sel_registerName(c"dockTile".as_ptr()));
        let label = if active {
            string(
                objc_getClass(c"NSString".as_ptr()),
                sel_registerName(c"stringWithUTF8String:".as_ptr()),
                c"!".as_ptr(),
            )
        } else {
            std::ptr::null_mut()
        };
        set(tile, sel_registerName(c"setBadgeLabel:".as_ptr()), label);
    }
}
