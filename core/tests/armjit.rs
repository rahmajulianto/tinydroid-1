#![cfg(all(target_arch = "aarch64", target_os = "android"))]
use tinydroid_core::a64::{cpu::{Cpu, Stop}, jit};
use std::time::Instant;

#[repr(align(4096))]
struct Loop([u32; 5]);

fn compare(code: &Loop, count: u64, budget: u32) -> (u128, u128) {
    let mut slow = Cpu::default();
    slow.pc = code.0.as_ptr() as u64;
    slow.x[..4].copy_from_slice(&[u64::MAX - 5, count, 19, 7]);
    slow.set_nzcv(0x9000_0000);
    let mut fast = slow.clone();
    let t = Instant::now();
    let expected = slow.interpret(budget);
    let baseline = t.elapsed().as_nanos();
    let t = Instant::now();
    let actual = fast.run(budget);
    let elapsed = t.elapsed().as_nanos();
    assert_eq!(actual, expected);
    assert_eq!((fast.pc, fast.x, fast.sp, fast.nzcv()), (slow.pc, slow.x, slow.sp, slow.nzcv()));
    if budget > 4 * count as u32 { assert_eq!(actual, (Stop::Brk(0), 4 * count as u32 + 1)); }
    (baseline, elapsed)
}

#[test]
fn native_loops() {
    // add x0,x0,x1; madd x0,x0,x2,x3; subs x1,x1,#1; b.ne loop; brk #0
    let mut code = Loop([0x8b010000, 0x9b020c00, 0xf1000421, 0x54ffffa1, 0xd4200000]);
    assert!(!jit::on());
    compare(&code, 80, 400);
    assert_eq!(jit::held(), 0);
    jit::enable();
    compare(&code, 80, 400);
    assert!(jit::held() > 0, "{}", jit::report());
    for budget in [0, 1, 3, 4, 5, 130, 319, 320, 321] { compare(&code, 80, budget); }
    let mut times = [compare(&code, 100_000, 400_001); 5];
    for t in &mut times[1..] { *t = compare(&code, 100_000, 400_001); }
    let mut slow = times.map(|x| x.0);
    let mut fast = times.map(|x| x.1);
    slow.sort_unstable(); fast.sort_unstable();
    println!("400000 guest instructions, median ns: interpreter {}, JIT {}; {}", slow[2], fast[2], jit::report());
    // Replace without a flush: never reuse an old loop. W writes clear high bits.
    code.0 = [0x4a020000, 0x11001c00, 0x51000421, 0x35ffffa1, 0xd4200000];
    compare(&code, 100, 401);
    assert!(jit::held() > 0);
    jit::invalidate(code.0.as_ptr() as u64 + 4, 4);
    assert_eq!(jit::held(), 0);
    // NOP is outside the compiler's allowlist: interpret, without mapping code.
    code.0[0] = 0xd503201f;
    compare(&code, 100, 401);
    assert_eq!(jit::held(), 0);
}
