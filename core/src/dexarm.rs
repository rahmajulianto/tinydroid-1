//! DEX integer loops and leaf methods with forward guards. No heap, calls or traps.
use crate::a64::jit::{self, Code};
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

static METHODS: AtomicUsize = AtomicUsize::new(0);
pub(super) fn method_runs() -> usize { METHODS.load(Relaxed) }

const HOT: u8 = 32;
const MAX: usize = 128; // code units before the back edge
#[derive(Default)]
struct Slot { key: (usize, usize, usize), hits: u8, code: Option<Code> }
thread_local! {
    static CACHE: RefCell<[Slot; 256]> = const { RefCell::new([const { Slot { key: (0,0,0), hits: 0, code: None } }; 256]) };
    static DEX: bool = std::env::var("TINYDROID_DEX").as_deref() != Ok("0");
}

pub(super) fn enabled() -> bool { jit::on() && DEX.with(|v| *v) }

// The immutable, static DEX code item fixes both the bytecode and register count.
// Keep methods separate from loops starting at PC zero, including rejected methods.
fn cached<T>(item: &'static [u8], start: usize, end: usize, nr: usize, run: impl FnOnce(&Code) -> T) -> Option<T> {
    let key = (item.as_ptr() as usize, start, end);
    CACHE.with_borrow_mut(|slots| {
        let index = ((key.0 >> 2) ^ start ^ (key.0 >> 10)) & 127;
        let s = &mut slots[if end == 0 { index + 128 } else { index }];
        if s.key != key { *s = Slot { key, ..Slot::default() }; }
        if s.hits < HOT { s.hits += 1; return None; }
        if nr != u16::from_le_bytes(item.get(..2)?.try_into().ok()?) as usize { return None; }
        if s.hits == HOT {
            s.hits += 1;
            let n = u32::from_le_bytes(item.get(12..16)?.try_into().ok()?) as usize;
            if end >= n { return None; }
            let bytes = item.get(16 + start * 2..16 + n * 2)?;
            let edge = if end == 0 {
                if n > MAX || u16::from_le_bytes(item[2..4].try_into().ok()?) as usize > nr { return None; }
                None
            } else { Some(end - start) };
            s.code = compile(bytes, edge, nr);
        }
        s.code.as_ref().map(run)
    })
}

pub(super) fn method(item: &'static [u8], frame: &[u32]) -> Option<u32> {
    cached(item, 0, 0, frame.len(), |code| {
        let run: unsafe extern "C" fn(*const u32) -> u32 = unsafe { std::mem::transmute(code.entry()) };
        let result = unsafe { run(frame.as_ptr()) };
        METHODS.fetch_add(1, Relaxed);
        result
    })
}

pub(super) fn back(item: &'static [u8], start: usize, end: usize, frame: &mut [u32], budget: &mut i32) -> Option<usize> {
    if end <= start || end - start > MAX || *budget <= 0 { return None; }
    cached(item, start, end, frame.len(), |code| {
        let run: unsafe extern "C" fn(*mut u32, i32) -> u64 = unsafe { std::mem::transmute(code.entry()) };
        let result = unsafe { run(frame.as_mut_ptr(), *budget) };
        let left = (result >> 32) as i32;
        jit::dex_ran((*budget as u32).wrapping_sub(left as u32) / 4);
        *budget = left;
        start + result as u32 as usize
    })
}

fn imm(out: &mut Vec<u32>, r: u32, v: u32) {
    out.push(0x5280_0000 | (v & 65535) << 5 | r);
    if v >> 16 != 0 { out.push(0x72a0_0000 | (v >> 16) << 5 | r); }
}

// x0 = frame, w1 = budget, w2 = resume offset, w3 = literal. Cache vregs
// in caller-saved w4..w17, loading before any branch and spilling at every exit.
fn compile(bytes: &[u8], edge: Option<usize>, nr: usize) -> Option<Code> {
    let end = edge.unwrap_or(bytes.len()/2 - 1);
    let word = |p: usize| Some(u16::from_le_bytes(bytes.get(2*p..2*p+2)?.try_into().ok()?) as u32);
    let mut regs = [0u32; 256];
    let mut loads = vec![0xd503_245f]; // bti c
    let mut reg = |v: u32| -> Option<u32> {
        if v as usize >= nr { return None; }
        let r = regs.get_mut(v as usize)?;
        if *r == 0 {
            if loads.len() > 14 { return None; }
            *r = loads.len() as u32 + 3;
            loads.push(0xb940_0000 | v << 10 | *r);
        }
        Some(*r)
    };
    let mut ops = Vec::new();
    let mut labels = [None; MAX + 1];
    let mut branches = Vec::new();
    let mut p = 0;
    loop {
        labels[p] = Some(ops.len());
        let i = word(p)?;
        let (op, aa, a, b) = (i & 255, i >> 8, i >> 8 & 15, i >> 12);
        if edge.is_none() && (op == 0x0f || i == 0x0e) {
            // The frame dies on return. No spills or budget debit for a forward-only leaf.
            let src = if op == 0x0f { reg(aa)? } else { 31 };
            ops.extend([0x2a00_03e0 | src << 16, 0xd65f_03c0]); // mov w0,src; ret
            if p == end { break; }
            p += 1;
        } else if (0x32..=0x3d).contains(&op) {
            let (x, y) = if op < 0x38 { (reg(a)?, reg(b)?) } else { (reg(aa)?, 31) };
            let cond = [0, 1, 11, 10, 12, 13][((op - 0x32) % 6) as usize];
            let target = (p as i32 + word(p+1)? as i16 as i32) as usize;
            ops.push(0x6b00_001f | y << 16 | x << 5); // cmp
            if p == end {
                if target != 0 || word(p+2).is_none() { return None; }
                imm(&mut ops, 2, (p+2) as u32);
                branches.push((ops.len(), None));
                ops.push(0x5400_0000 | (cond ^ 1));
                break;
            }
            if target <= p || target >= bytes.len()/2 { return None; }
            let label = if target <= end { Some(target) } else {
                // Return to the interpreter at the taken forward target.
                imm(&mut ops, 2, target as u32);
                None
            };
            branches.push((ops.len(), label));
            ops.push(0x5400_0000 | cond);
            p += 2;
        } else if edge == Some(p) {
            let delta = match op {
                0x28 => aa as i8 as i32,
                0x29 => word(p+1)? as i16 as i32,
                0x2a => (word(p+1)? | word(p+2)? << 16) as i32,
                _ => return None,
            };
            if delta != -(end as i32) { return None; }
            break;
        } else {
            match op {
                0x00 if i == 0 => (),
                0x01 | 0x02 | 0x7b | 0x7c => {
                    let (d, x) = if op == 2 { p += 1; (reg(aa)?, reg(word(p)?)?) } else { (reg(a)?, reg(b)?) };
                    let base = match op { 0x7b => 0x4b00_03e0, 0x7c => 0x2a20_03e0, _ => 0x2a00_03e0 };
                    ops.push(base | x << 16 | d);
                }
                0x12 => imm(&mut ops, reg(a)?, (i as i16 >> 12) as u32),
                0x13..=0x15 => {
                    p += 1;
                    let v = word(p)?;
                    let v = match op { 0x13 => v as i16 as u32, 0x14 => { p += 1; v | word(p)? << 16 }, _ => v << 16 };
                    imm(&mut ops, reg(aa)?, v);
                }
                0x90..=0x9a | 0xb0..=0xba | 0xd0..=0xe2 => {
                    let (kind, d, mut x, mut y) = if op < 0xb0 {
                        p += 1;
                        let w = word(p)?;
                        (op-0x90, reg(aa)?, reg(w & 255)?, reg(w >> 8)?)
                    } else if op < 0xd0 {
                        (op-0xb0, reg(a)?, reg(a)?, reg(b)?)
                    } else {
                        p += 1;
                        let w = word(p)?;
                        if op < 0xd8 {
                            imm(&mut ops, 3, w as i16 as u32);
                            (op-0xd0, reg(a)?, reg(b)?, 3)
                        } else {
                            imm(&mut ops, 3, (w as i16 >> 8) as u32);
                            (op-0xd8, reg(aa)?, reg(w & 255)?, 3)
                        }
                    };
                    if kind == 1 && op >= 0xd0 { std::mem::swap(&mut x, &mut y); } // rsub
                    let base = match kind {
                        0 => 0x0b00_0000, 1 => 0x4b00_0000, 2 => 0x1b00_7c00,
                        5 => 0x0a00_0000, 6 => 0x2a00_0000, 7 => 0x4a00_0000,
                        8 => 0x1ac0_2000, 9 => 0x1ac0_2800, 10 => 0x1ac0_2400,
                        _ => return None, // division may throw
                    };
                    ops.push(base | y << 16 | x << 5 | d);
                }
                _ => return None,
            }
            p += 1;
        }
        if p > end { return None; }
    }
    if edge.is_some() {
        // Only the validated back edge can repeat. Debit exactly as jump! does.
        ops.extend([0x5280_0002, 0x7100_1021]); // mov w2,#0; subs w1,w1,#4
        ops.push(0x5400_000c | ((0u32.wrapping_sub(ops.len() as u32) & 0x7ffff) << 5)); // b.gt
    }
    for (at, label) in branches {
        let dest = match label { Some(t) => labels[t]?, None => ops.len() };
        ops[at] |= ((dest - at) as u32) << 5;
    }
    let n = loads.len();
    loads.extend(ops);
    if edge.is_some() {
        for j in 1..n { loads.push(loads[j] & !0x0040_0000); } // str
        loads.extend([0xaa01_8040, 0xd65f_03c0]); // orr x0,x2,x1,lsl #32; ret
    }
    Code::new(&loads)
}
