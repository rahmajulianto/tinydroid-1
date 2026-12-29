//! Android ARM64: compile hot, single-page loops. The interpreter owns faults and
//! side exits. Prove guest memory ranges for the entire slice before entering a leaf.
#[path = "armvec.rs"]
mod armvec;
#[path = "armmem.rs"]
mod armmem;
pub use armmem::memory;
use super::cpu::{Cpu, rd, rn, rm, sext};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static ENABLED: AtomicBool = AtomicBool::new(false);
static DENIED: AtomicBool = AtomicBool::new(false);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static NATIVE: AtomicUsize = AtomicUsize::new(0);
static DEX: AtomicUsize = AtomicUsize::new(0);

pub fn enable() { ENABLED.store(true, Relaxed); }
pub fn on() -> bool { ENABLED.load(Relaxed) && !DENIED.load(Relaxed) }
pub fn held() -> usize { BYTES.load(Relaxed) }
pub fn why() -> Option<&'static str> { DENIED.load(Relaxed).then_some("cannot publish ARM64 code") }
pub fn dex_ran(n: u32) { DEX.fetch_add(n as usize, Relaxed); }
pub fn native_instructions() -> usize { NATIVE.load(Relaxed) }
pub fn report() -> String {
    format!("ARM64 JIT {}: {} native instructions, {} DEX iterations, {} Java methods, {} KiB", if on() { "on" } else { "off" }, native_instructions(), DEX.load(Relaxed), crate::interp::method_runs(), held() >> 10)
}

// One immutable mapping per leaf. Never writable and executable at once.
pub struct Code { ptr: *mut libc::c_void, size: usize }
impl Code {
    pub fn new(words: &[u32]) -> Option<Self> {
        if !on() || words.is_empty() { return None; }
        extern "C" { fn __clear_cache(start: *mut u8, end: *mut u8); }
        let len = std::mem::size_of_val(words);
        unsafe {
            let page = libc::sysconf(libc::_SC_PAGESIZE);
            if page <= 0 { return None; }
            let size = len.next_multiple_of(page as usize);
            let ptr = libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0);
            if ptr == libc::MAP_FAILED { return None; }
            std::ptr::copy_nonoverlapping(words.as_ptr(), ptr.cast(), words.len());
            __clear_cache(ptr.cast(), ptr.cast::<u8>().add(len));
            if libc::mprotect(ptr, size, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                libc::munmap(ptr, size);
                DENIED.store(true, Relaxed);
                return None;
            }
            BYTES.fetch_add(size, Relaxed);
            Some(Self { ptr, size })
        }
    }
    pub fn entry(&self) -> usize { self.ptr as usize }
}
impl Drop for Code {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.ptr, self.size); }
        BYTES.fetch_sub(self.size, Relaxed);
    }
}

const HOT: u8 = 32;
const MAX: usize = 64;
#[derive(Default)]
struct Slot { pc: u64, end: u64, hits: u8, words: Vec<u32>, code: Option<Leaf> }
struct Leaf { code: Code, memory: armmem::Plan, vector: bool }
thread_local! { static CACHE: RefCell<Box<[Slot]>> = RefCell::new((0..256).map(|_| Slot::default()).collect()); }

pub fn invalidate(start: u64, len: u64) {
    if !on() { return; }
    CACHE.with_borrow_mut(|slots| {
        for s in slots.iter_mut() {
            if s.pc < start.saturating_add(len) && s.end >= start { *s = Slot::default(); }
        }
    });
}

// Called only for a taken backward branch on the already checked instruction page.
pub(super) fn back(c: &mut Cpu, end: u64, left: u32) -> u32 {
    let n = ((end - c.pc) / 4 + 1) as u32;
    if n > MAX as u32 || left < n { return 0; }
    CACHE.with_borrow_mut(|slots| {
        let s = &mut slots[((end >> 2 ^ end >> 12) & 255) as usize];
        if (s.pc, s.end) != (c.pc, end) { *s = Slot { pc: c.pc, end, ..Slot::default() }; }
        if s.hits < HOT { s.hits += 1; return 0; }
        if s.hits == HOT {
            s.hits += 1;
            let mut words = [0; MAX];
            let words = &mut words[..n as usize];
            for (j, w) in words.iter_mut().enumerate() { *w = unsafe { (c.pc as *const u32).add(j).read_volatile() }; }
            s.code = compile(words);
            if s.code.is_some() { s.words.extend_from_slice(words); }
        }
        let Some(code) = &s.code else { return 0 };
        // Also catch writes that did not issue an instruction-cache flush.
        if s.words.iter().enumerate().any(|(j, &w)| unsafe { (c.pc as *const u32).add(j).read_volatile() != w }) {
            *s = Slot::default();
            return 0;
        }
        if code.vector && c.fpcr != 0 { return 0; }
        let rounds = code.memory.limit(c, left / n);
        if rounds == 0 { return 0; }
        let run: unsafe extern "C" fn(*mut u64, u32, u32) -> u64 = unsafe { std::mem::transmute(code.code.entry()) };
        let flags = c.nzcv();
        let result = unsafe { run((c as *mut Cpu).cast::<u64>().add(1), rounds, flags) };
        c.set_nzcv(result as u32);
        let remaining = (result >> 32) as u32;
        // A conditional exit occurs before the native iteration counter is decremented.
        if remaining != 0 { c.pc = end + 4; }
        let used = (rounds - remaining + u32::from(remaining != 0)) * n;
        NATIVE.fetch_add(used as usize, Relaxed);
        used
    })
}

// x0 = guest x[], w1 = remaining iterations, x2 = NZCV then scratch. x3..x15
// cache guest registers. x16/x17 save the host FP state around vector loops.
fn compile(words: &[u32]) -> Option<Leaf> {
    let (&branch, body) = words.split_last()?;
    let delta = sext((branch >> 5 & 0x7ffff) as u64, 19) as i64;
    if delta != -(body.len() as i64) { return None; }
    let mut regs = [0u32; 32];
    let mut next = 3;
    let mut reg = |r: usize| -> Option<u32> {
        if r == 31 { return Some(31); }
        if regs[r] == 0 {
            if next > 15 { return None; }
            regs[r] = next;
            next += 1;
        }
        Some(regs[r])
    };
    // Invert the guest condition to skip SUB/CBNZ. No guest branch offset survives.
    let exit = if branch & 0xff00_0010 == 0x5400_0000 && branch & 15 < 14 {
        0x5400_0060 | ((branch & 15) ^ 1)
    } else if branch & 0x7e00_0000 == 0x3400_0000 {
        ((branch ^ 0x0100_0000) & 0xff00_0000) | 0x60 | reg(rd(branch))?
    } else { return None };
    let mut ops = Vec::with_capacity(body.len());
    let mut dirty = 0u32;
    let mut vector = false;
    let mut memory = armmem::Plan::default();
    for &i in body {
        if armvec::emit(i, &mut ops) { vector = true; continue; }
        if armmem::access(i) {
            memory.emit(i, &mut ops, &mut reg, &mut dirty)?;
            continue;
        }
        let d = rd(i);
        let dst = reg(d)?;
        let src = reg(rn(i))?;
        let op = if i & 0x1f80_0000 == 0x1100_0000 {
            // ADD/SUB immediate: register 31 can mean SP rather than zero.
            if rn(i) == 31 || d == 31 && i & (1 << 29) == 0 { return None; }
            (i & !0x3ff) | src << 5 | dst
        } else if i & 0x1f20_0000 == 0x0b00_0000 || i & 0x1f00_0000 == 0x0a00_0000 {
            // Shifted ADD/SUB or logical register. Exclude reserved shifts.
            if i >> 31 == 0 && i & 0x8000 != 0 || i & 0x0100_0000 != 0 && i >> 22 & 3 == 3 { return None; }
            (i & !0x001f_03ff) | reg(rm(i))? << 16 | src << 5 | dst
        } else if i & 0x7fe0_0000 == 0x1b00_0000 {
            // MADD/MSUB, including MUL.
            (i & !0x001f_7fff) | reg(rm(i))? << 16 | reg((i >> 10 & 31) as usize)? << 10 | src << 5 | dst
        } else { return None };
        ops.push(op);
        dirty |= 1 << d;
    }
    memory.finish(&mut dirty)?;
    let mut out = vec![0xd51b_4202]; // msr nzcv,x2
    if vector { out.extend([0xd53b_4410, 0xd53b_4431, 0xd51b_441f]); } // save FPCR/FPSR, use default FPCR
    for (r, &h) in regs.iter().enumerate() {
        if h != 0 { out.push(0xf940_0000 | (r as u32) << 10 | h); }
    }
    let start = out.len();
    out.extend(ops);
    out.extend([exit, 0x5100_0421]); // sub w1,w1,#1 (keep guest flags)
    out.push(0x3500_0001 | (((start as i32 - out.len() as i32) as u32 & 0x7ffff) << 5));
    for (r, &h) in regs.iter().enumerate() {
        if h != 0 && dirty & (1 << r) != 0 { out.push(0xf900_0000 | (r as u32) << 10 | h); }
    }
    if vector { out.extend([0xd51b_4410, 0xd51b_4431]); } // restore FPCR/FPSR
    // mrs x0,nzcv; orr x0,x0,x1,lsl #32; ret
    out.extend([0xd53b_4200, 0xaa01_8000, 0xd65f_03c0]);
    Some(Leaf { code: Code::new(&out)?, memory, vector })
}
