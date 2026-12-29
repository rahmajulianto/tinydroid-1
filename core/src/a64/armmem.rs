//! Integer and vector LDR/STR. A base is invariant or advanced by one
//! positive post-index per trip. No guest-controlled writes to a base.
use super::{Cpu, rd, rn};
use std::sync::OnceLock;

static AVAILABLE: OnceLock<fn(usize, bool) -> usize> = OnceLock::new();
/// # Safety
/// The callback must only return contiguous readable (or writable) guest bytes
/// that remain mapped and accessible until the next interpreter dispatch.
pub unsafe fn memory(available: fn(usize, bool) -> usize) { let _ = AVAILABLE.set(available); }

struct Access { base: usize, offset: usize, width: usize, step: usize, write: bool }
#[derive(Default)]
pub(super) struct Plan(Vec<Access>);

pub(super) fn access(i: u32) -> bool {
    i & 0x3b00_0000 == 0x3900_0000 || i & 0x3b20_0c00 == 0x3800_0400
}

impl Plan {
    pub(super) fn emit(&mut self, i: u32, ops: &mut Vec<u32>, reg: &mut impl FnMut(usize) -> Option<u32>, dirty: &mut u32) -> Option<()> {
        let (base, t) = (rn(i), rd(i));
        let vector = i & (1 << 26) != 0;
        let write = i & (1 << 22) == 0;
        let size = i >> 30;
        let width = if i & (1 << 23) == 0 { 1 << size } else if vector && size == 0 { 16 } else { return None };
        if base == 31 { return None; } // SP belongs to the host; never encode it.
        let (offset, step) = if i & (1 << 24) != 0 {
            (((i >> 10 & 4095) as usize) * width, 0)
        } else {
            let step = (i >> 12 & 511) as usize;
            if step == 0 || step >= 256 || !vector && base == t { return None; }
            (0, step)
        };
        if self.0.iter().any(|a| a.base == base && (step != 0 || a.step != 0)) { return None; }
        self.0.push(Access { base, offset, width, step, write });
        let op = (i & !0x3ff) | reg(base)? << 5;
        if vector {
            // x2 = &Cpu.v; q0 is local to this operation. Scalar loads zero high lanes.
            ops.push(0x9104_2002);
            let slot = (t as u32) << 10 | 2 << 5;
            if write { ops.push(0x3dc0_0000 | slot); }
            ops.push(op);
            if !write { ops.push(0x3d80_0000 | slot); }
        } else {
            if !write { *dirty |= 1 << t; }
            ops.push(op | reg(t)?);
        }
        Some(())
    }

    pub(super) fn finish(&self, dirty: &mut u32) -> Option<()> {
        for a in &self.0 {
            if *dirty & (1 << a.base) != 0 { return None; }
            if a.step != 0 { *dirty |= 1 << a.base; }
        }
        Some(())
    }

    pub(super) fn limit(&self, c: &Cpu, mut rounds: u32) -> u32 {
        for a in &self.0 {
            let Some(start) = (c.x[a.base] as usize).checked_add(a.offset) else { return 0 };
            if !c.plain(start as u64) { return 0; }
            let mut bytes = crate::a64::blok::available(start);
            if bytes == 0 { bytes = AVAILABLE.get().map_or(0, |f| f(start, a.write)); }
            if bytes < a.width { return 0; }
            if a.step != 0 { rounds = (rounds as usize).min(1 + (bytes - a.width) / a.step) as u32; }
            // A self-modifying loop must reread the next instruction after the store.
            if a.write && start < c.pc as usize + 256 && start + (rounds as usize - 1) * a.step + a.width > c.pc as usize { return 0; }
        }
        rounds
    }
}
