//! Report the actual native module supplying the external library.
#[cfg(unix)]
fn image() -> std::path::PathBuf {
    use std::ffi::{c_char, c_int, c_void, CStr};
    #[repr(C)]
    struct DlInfo {
        file: *const c_char,
        base: *mut c_void,
        symbol: *const c_char,
        address: *mut c_void,
    }
    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    extern "C" {
        fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
    }
    let mut i = std::mem::MaybeUninit::<DlInfo>::zeroed();
    assert_ne!(
        unsafe { dladdr(raw::mdb_version as *const c_void, i.as_mut_ptr()) },
        0
    );
    let i = unsafe { i.assume_init() };
    std::path::PathBuf::from(unsafe { CStr::from_ptr(i.file) }.to_str().unwrap())
}
#[cfg(windows)]
fn image() -> std::path::PathBuf {
    use std::{ffi::c_void, os::windows::ffi::OsStringExt};
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetModuleFileNameW(module: *mut c_void, out: *mut u16, len: u32) -> u32;
    }
    // Unique library name avoids matching an unrelated installed LMDB.
    let name: Vec<u16> = "p6_lmdb_shared.dll\0".encode_utf16().collect();
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    let mut path = vec![0u16; 32768];
    // NULL returns the executable path (the static arm).
    let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    assert!(n > 0 && n < path.len());
    std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..n]))
}
fn main() {
    let (mut a, mut b, mut c) = (0, 0, 0);
    unsafe { raw::mdb_version(&mut a, &mut b, &mut c) };
    assert_eq!((a, b, c), (1, 0, 3));
    println!("{}", image().canonicalize().unwrap().display());
}
