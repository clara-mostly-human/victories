//! Big tables read straight from their files: nothing is copied, all programs that have the same file open share the memory, and
//! what isn't looked at never takes any.

use std::path::Path;

/// The bytes of a file, there until the program ends. (The file must not be written to in that time: put a new one in its place.)
#[cfg(unix)]
pub fn file(path: &Path) -> std::io::Result<&'static [u8]> {
    use std::ffi::c_void;
    use std::os::fd::AsRawFd;
    extern "C" {
        fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
    }
    // (the same numbers on Linux and macOS)
    const READ: i32 = 1;
    const SHARED: i32 = 1;
    let f = std::fs::File::open(path)?;
    let len = f.metadata()?.len() as usize;
    if len == 0 {
        return Ok(&[]);
    }
    let at = unsafe { mmap(std::ptr::null_mut(), len, READ, SHARED, f.as_raw_fd(), 0) };
    if at as isize == -1 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { std::slice::from_raw_parts(at as *const u8, len) })
}

#[cfg(not(unix))]
pub fn file(path: &Path) -> std::io::Result<&'static [u8]> {
    Ok(Box::leak(std::fs::read(path)?.into_boxed_slice()))
}
