#![cfg(all(target_arch = "aarch64", target_os = "android"))]
use tinydroid_core::a64::{cpu::{Cpu, Stop}, jit};
use std::cell::Cell;

#[repr(align(4096))]
struct Loop([u32; 6]);
thread_local! { static RANGES: Cell<[(usize, usize); 2]> = const { Cell::new([(0, 0); 2]) }; }
fn bytes(a: usize, write: bool) -> usize {
    let (p, n) = RANGES.get()[write as usize];
    n.saturating_sub(a.wrapping_sub(p))
}

#[test]
fn memory_loops() {
    jit::enable();
    // The test buffers live through every dispatch on this thread.
    unsafe { jit::memory(bytes); }
    let src: [u64; 256] = std::array::from_fn(|i| (i as u64 + 1) * 0x100010001);
    let mut dst = [0u64; 256];
    let mut words = Loop([0, 0, 0, 0xf1000421, 0x54ffff81, 0xd4200000]);
    for (load, add, store, stride) in [
        (0x38401445, 0x110004a5, 0x38001465, 1), // byte
        (0xb8404445, 0x110004a5, 0xb8004465, 4), // word
        (0xf9400445, 0x910004a5, 0xf9000865, 0), // invariant bases, scaled offsets
        (0x3cc10440, 0x4ea18400, 0x3c810460, 16), // Q load, vector add, Q store
        (0xfc408440, 0x1e612800, 0xfc008460, 8), // D load, floating add, D store
    ] {
        words.0[..3].copy_from_slice(&[load, add, store]);
        let pc = words.0.as_ptr() as u64;
        jit::invalidate(pc, 24);
        let mut c = Cpu::default();
        c.pc = pc;
        c.x[1] = 100;
        c.x[2] = src.as_ptr() as u64;
        c.x[3] = dst.as_mut_ptr() as u64;
        c.v[1] = [1f64.to_bits(), 3];
        dst.fill(0);
        let initial = c.clone();
        let mut slow = c.clone();
        assert_eq!(slow.interpret(600), (Stop::Brk(0), 501));
        let expected = dst;
        dst.fill(0);
        // Only 60 iterations are inside the admitted region. The rest must resume
        // in the interpreter, with no missing or repeated post-index updates.
        let len = if stride == 0 { 24 } else { stride * 60 };
        RANGES.set([(c.x[2] as usize, len), (c.x[3] as usize, len)]);
        let before = jit::native_instructions();
        assert_eq!(c.run(600), (Stop::Brk(0), 501));
        assert_eq!(jit::native_instructions() - before, if stride == 0 { 335 } else { 135 });
        assert_eq!(dst, expected);
        assert_eq!((c.pc, c.x, c.v, c.nzcv()), (slow.pc, slow.x, slow.v, slow.nzcv()));
        if stride == 0 {
            let mut baseline = initial.clone();
            baseline.x[1] = 50_000;
            let mut fast = baseline.clone();
            let t = std::time::Instant::now();
            let expected = baseline.interpret(250_001);
            let slow = t.elapsed();
            let t = std::time::Instant::now();
            let actual = fast.run(250_001);
            let elapsed = t.elapsed();
            assert_eq!((actual, fast.x), (expected, baseline.x));
            println!("load/store 50000 iterations: interpreter {slow:?}, JIT {elapsed:?}");
        }
        // A readable source does not grant permission to write the destination.
        c.pc = pc;
        c.x[1] = 100;
        c.x[2] = src.as_ptr() as u64;
        c.x[3] = dst.as_mut_ptr() as u64;
        RANGES.set([(c.x[2] as usize, 2048), (0, 0)]);
        let before = jit::native_instructions();
        assert_eq!(c.run(600), (Stop::Brk(0), 501));
        assert_eq!(jit::native_instructions(), before);
    }
    RANGES.set([(0, 0); 2]);
}
