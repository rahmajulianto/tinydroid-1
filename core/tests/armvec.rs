#![cfg(all(target_arch = "aarch64", target_os = "android"))]
use tinydroid_core::a64::{cpu::{Cpu, Stop}, jit};

#[repr(align(4096))]
struct Loop([u32; 13]);

#[test]
fn mixed_vector_loop() {
    let code = Loop([
        0x1e7e_2bff, // fadd d31,d31,d30
        0x1f05_0c83, // fmadd s3,s4,s5,s3
        0x1e61_c3c6, // fsqrt d6,d30
        0x4e29_cd07, // fmla v7.4s,v8.4s,v9.4s
        0x0e29_d54a, // fadd v10.2s,v10.2s,v9.2s
        0x6e6d_dd8b, // fmul v11.2d,v12.2d,v13.2d
        0x4eef_85ce, // add v14.2d,v14.2d,v15.2d
        0x2e31_1e10, // eor v16.8b,v16.8b,v17.8b
        0x4eb3_9652, // mla v18.4s,v18.4s,v19.4s
        0x1e75_1bd4, // fdiv d20,d30,d21
        0x1e76_23e0, // fcmp d31,d22
        0x54ff_feab, // b.lt loop
        0xd420_0000,
    ]);
    let mut initial = Cpu::default();
    initial.pc = code.0.as_ptr() as u64;
    initial.fpsr = 0x10;
    for (k, v) in initial.v.iter_mut().enumerate() { *v = [k as u64 + 1, !k as u64]; }
    initial.v[3][0] = 0;
    initial.v[4][0] = 1.5f32.to_bits() as u64;
    initial.v[5][0] = 0.25f32.to_bits() as u64;
    initial.v[7] = [0, 0];
    initial.v[8] = [0x4000_0000_3f80_0000, 0x7f80_0123_8000_0000];
    initial.v[9] = [0xbf80_0000_3f00_0000, 0x4000_0000_4000_0000];
    initial.v[12] = [2f64.to_bits(), (-0.0f64).to_bits()];
    initial.v[13] = [3f64.to_bits(), 1f64.to_bits()];
    initial.v[21][0] = 0;
    initial.v[22][0] = 81f64.to_bits();
    initial.v[30][0] = 1f64.to_bits();
    initial.v[31][0] = 0;
    jit::enable();
    for budget in [973, 601, 972, 1000] {
        let before = jit::native_instructions();
        let mut slow = initial.clone();
        let mut fast = initial.clone();
        let expected = slow.interpret(budget);
        if budget >= 973 { assert_eq!(expected, (Stop::Brk(0), 973)); }
        assert_eq!(fast.run(budget), expected);
        assert!(jit::native_instructions() > before, "{}", jit::report());
        assert_eq!((fast.pc, fast.x, fast.nzcv()), (slow.pc, slow.x, slow.nzcv()));
        assert_eq!((fast.fpcr, fast.fpsr), (slow.fpcr, slow.fpsr));
        assert_eq!(fast.v, slow.v);
    }
    initial.v[22][0] = 10_000f64.to_bits();
    let mut slow = initial.clone();
    let mut fast = initial.clone();
    let t = std::time::Instant::now();
    let expected = slow.interpret(120_001);
    let baseline = t.elapsed();
    let t = std::time::Instant::now();
    let actual = fast.run(120_001);
    let elapsed = t.elapsed();
    assert_eq!((actual, fast.v), (expected, slow.v));
    println!("FP/NEON 10000 iterations: interpreter {baseline:?}, JIT {elapsed:?}");
    initial.fpcr = 1 << 22;
    let before = jit::native_instructions();
    let mut slow = initial.clone();
    assert_eq!(initial.run(1000), slow.interpret(1000));
    assert_eq!(initial.v, slow.v);
    assert_eq!(jit::native_instructions(), before);
}
