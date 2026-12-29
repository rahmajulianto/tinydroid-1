//! What the C library of Android has and the crate `libc` does not say, or has by another name.
use libc::{c_int, c_void, off64_t, size_t};
extern "C" {
    pub fn dup3(from: c_int, to: c_int, flags: c_int) -> c_int;
    pub fn sync_file_range(fd: c_int, at: off64_t, n: off64_t, flags: u32) -> c_int;
    pub fn mremap(a: *mut c_void, old: size_t, new: size_t, flags: c_int, ...) -> *mut c_void;
    #[link_name = "__errno"]
    pub fn __errno_location() -> *mut c_int;
}
/// Its allocator gives memory back by itself.
pub unsafe fn malloc_trim(_: size_t) -> c_int { 0 }
/// Android ends an app that makes a system call which is not on its list. Here such a call fails as in a kernel that does not know it, and whoever made it has another way.
pub fn init() {
    unsafe {
        let mut s: libc::sigaction = std::mem::zeroed();
        s.sa_sigaction = unknown as *const () as usize;
        s.sa_flags = libc::SA_SIGINFO | libc::SA_NODEFER;
        libc::sigaction(libc::SIGSYS, &s, std::ptr::null_mut());
    }
}
extern "C" fn unknown(_: c_int, _: *mut libc::siginfo_t, ctx: *mut c_void) {
    unsafe {
        let m = &mut (*(ctx as *mut libc::ucontext_t)).uc_mcontext;
        #[cfg(target_arch = "aarch64")]
        { m.regs[0] = -libc::ENOSYS as i64 as _; }
        #[cfg(target_arch = "x86_64")]
        { m.gregs[libc::REG_RAX as usize] = -libc::ENOSYS as _; }
    }
}
