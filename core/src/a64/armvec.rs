//! Register-only operations under FPCR=0. Like simd.rs, leave guest FPSR alone.
use super::{rd, rm, rn};

// x2 points at v[0]. Only guest register indices enter memory offsets.
fn load(r: usize, scratch: u32) -> u32 { 0x3dc0_0040 | (r as u32) << 10 | scratch }

pub(super) fn emit(i: u32, ops: &mut Vec<u32>) -> bool {
    const DOUBLE: u32 = 1 << 22;
    const Q: u32 = 1 << 30;
    const SIZE: u32 = 3 << 22;
    let unary = i & !0x3ff;
    let binary = unary & !0x001f_0000;
    let vec = binary & !(Q | SIZE);
    let (d, n, m) = (rd(i), rn(i), rm(i));
    let mut acc = None;
    let mut second = true;
    let mut store = true;
    // Destination v0; sources v1,v2. Validate every non-register bit before
    // appending anything, including the optional third source (also v0).
    let op = if matches!(unary & !DOUBLE, 0x1e20_4000 | 0x1e20_c000 | 0x1e21_4000 | 0x1e21_c000) {
        // FMOV, FABS, FNEG, FSQRT
        second = false;
        unary
    } else if binary & !(DOUBLE | 0x7000) == 0x1e20_0800 {
        // FMUL, FDIV, FADD, FSUB, FMAX, FMIN, FMAXNM, FMINNM
        binary
    } else if binary & !(DOUBLE | 0x0020_fc00) == 0x1f00_0000 {
        // FMADD, FMSUB, FNMADD, FNMSUB
        acc = Some((i >> 10 & 31) as usize);
        binary & !0x7c00
    } else if binary & !DOUBLE == 0x1e20_2000 && (d == 0 || d == 8 && m == 0) {
        // FCMP register or #0.0. NZCV stays live for the loop branch.
        store = false;
        second = d == 0;
        binary | d as u32
    } else {
        let size = i >> 22 & 3;
        let q = i & Q != 0;
        match vec {
            // AND/BIC/ORR/ORN and EOR/BSL/BIT/BIF
            0x0e20_1c00 => (),
            0x2e20_1c00 => if size != 0 { acc = Some(d); },
            // ADD/SUB, CMTST/CMEQ; no single 64-bit lane.
            0x0e20_8400 | 0x2e20_8400 | 0x0e20_8c00 | 0x2e20_8c00 if q || size != 3 => (),
            0x0e20_9c00 if size != 3 => (), // MUL
            0x0e20_9400 | 0x2e20_9400 if size != 3 => acc = Some(d), // MLA/MLS
            // FADD/FSUB, FMAX/FMIN, FMAXNM/FMINNM, FMLA/FMLS
            0x0e20_d400 | 0x0e20_f400 | 0x0e20_c400 if q || size & 1 == 0 => (),
            0x0e20_cc00 if q || size & 1 == 0 => acc = Some(d),
            // FMUL/FDIV
            0x2e20_dc00 | 0x2e20_fc00 if size == 0 || size == 1 && q => (),
            _ => return false,
        }
        binary
    };
    ops.extend([0x9104_2002, load(n, 1)]); // add x2,x0,#264
    if second { ops.push(load(m, 2)); }
    if let Some(a) = acc { ops.push(load(a, 0)); }
    ops.push(op | 1 << 5 | (second as u32) << 17);
    // Scalar and 64-bit vector operations clear high lanes in hardware.
    if store { ops.push(0x3d80_0040 | (d as u32) << 10); }
    true
}
