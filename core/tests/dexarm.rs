#![cfg(all(target_arch = "aarch64", target_os = "android"))]
use tinydroid_core::a64;
#[path = "../src/dexarm.rs"]
mod dexarm;

fn item(words: &[u16]) -> &'static [u8] {
    let mut data = vec![0; 16];
    data[0] = 4;
    data[2] = 2;
    data[12..16].copy_from_slice(&(words.len() as u32).to_le_bytes());
    for w in words { data.extend(w.to_le_bytes()); }
    data.leak()
}

#[test]
fn integer_methods() {
    a64::jit::enable();
    assert!(dexarm::enabled());
    // static int mix(int x, int y) { int t = x*31 + y; return t < 0 ? ~t : t >>> y; }
    let mix = item(&[0x00da, 0x1f02, 0x30b0, 0x003b, 4, 0x007c, 0x000f, 0x019a, 0x0300, 0x010f]);
    let frame = [0xdead, 0xbeef, 1, 2];
    for _ in 0..32 { assert_eq!(dexarm::method(mix, &frame), None); }
    let before = dexarm::method_runs();
    for x in [0u32, 1, 0x8000_0000, u32::MAX] {
        for y in [0, 1, 31, 32, 35, u32::MAX] {
            let t = x.wrapping_mul(31).wrapping_add(y);
            let want = if (t as i32) < 0 { !t } else { t >> (y & 31) };
            assert_eq!(dexarm::method(mix, &[123, 456, x, y]), Some(want));
        }
    }
    assert_eq!(dexarm::method(mix, &frame[..3]), None);
    assert_eq!(dexarm::method_runs() - before, 24);
    for words in [&[0x040f][..], &[0x020f, 0x0071], &[0x0093, 0x0302, 0x000f],
                  &[0x0238, 1, 0x020f], &[0x0238, 0, 0x020f], &[0x0014, 0x000f],
                  &[0x0311], &[0x0012], &[0x000e; 129]] {
        let bad = item(words);
        for _ in 0..34 { assert_eq!(dexarm::method(bad, &frame), None); }
    }
}
#[test]
fn integer_loops() {
    a64::jit::enable();
    assert!(dexarm::enabled());
    // while (i < limit) { sum += i*7; sum ^= sum >>> 3; if (!(i&15)) sum -= 11; i++; }
    let dex = item(&[0x1035, 17, 0x03da, 0x0700, 0x32b0, 0x03e2, 0x0302, 0x32b7,
                     0x03dd, 0x0f00, 0x0339, 4, 0x02d8, 0xf502, 0x00d8, 0x0100,
                     0xf028, 0x000e]);
    for _ in 0..32 { dexarm::back(dex, 0, 16, &mut [0;4], &mut 5); }
    for mut budget in [1, 4, 5, 128, 4096] {
        let mut frame = [0u32, 77, 0xffff_fffe, 99];
        let [mut i, limit, mut sum, mut tmp] = frame;
        let mut left = budget;
        let pc = loop {
            if i >= limit { break 17; }
            sum = sum.wrapping_add(i*7);
            sum ^= sum >> 3;
            tmp = i & 15;
            if tmp == 0 { sum = sum.wrapping_sub(11); }
            i += 1;
            left -= 4;
            if left <= 0 { break 0; }
        };
        assert_eq!(dexarm::back(dex, 0, 16, &mut frame, &mut budget), Some(pc));
        assert_eq!((frame,budget), ([i,limit,sum,tmp],left));
    }
    let tail = item(&[0x00d8, 0xff00, 0x003c, 0xfffe, 0x000e]);
    for _ in 0..32 { dexarm::back(tail, 0, 2, &mut [0;4], &mut 5); }
    let mut frame = [5,0,0,0];
    let mut budget = 21;
    assert_eq!(dexarm::back(tail, 0, 2, &mut frame, &mut budget), Some(4));
    assert_eq!((frame[0], budget), (0,5));
    for bad in [&[0x04d8, 0x0100, 0xfe28][..], &[0x0038, 1, 0xfe28], &[0x0012, 0x0012, 0x0029]] {
        let bad = item(bad);
        for _ in 0..34 { assert_eq!(dexarm::back(bad, 0, 2, &mut frame, &mut budget), None); }
    }
}
