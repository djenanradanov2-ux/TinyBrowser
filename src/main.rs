//! Starts TinyBrowser. The window is in browser.qml, and Chromium comes from Qt WebEngine.

use std::ffi::{c_char, c_int, CString};
use std::os::unix::ffi::OsStringExt;

extern "C" {
    fn run_browser(argc: c_int, argv: *mut *mut c_char, qml: *const c_char, check: bool) -> c_int;
}

fn main() {
    let check = std::env::args_os().nth(1).is_some_and(|a| a == "--check");
    let qml = CString::new(include_str!("browser.qml")).unwrap();
    let args: Vec<CString> =
        std::env::args_os().map(|a| CString::new(a.into_vec()).unwrap()).collect();
    let mut argv: Vec<*mut c_char> = args.iter().map(|a| a.as_ptr().cast_mut()).collect();
    let argc = argv.len() as c_int;
    argv.push(std::ptr::null_mut());
    // SAFETY: Qt may reorder argv but doesn't write to the strings. Everything outlives the call.
    let code = unsafe { run_browser(argc, argv.as_mut_ptr(), qml.as_ptr(), check) };
    std::process::exit(code);
}
