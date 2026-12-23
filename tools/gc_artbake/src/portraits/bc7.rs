//! A BC7 decoder, for reading the material textures back out of the model
//! packs (the portraits are drawn on the processor, not the GPU).

/// The 64 two-subset partitions: bit `i` set puts texel `i` in subset 1.
#[rustfmt::skip]
const SPLIT2: [u16; 64] = [
    0xcccc, 0x8888, 0xeeee, 0xecc8, 0xc880, 0xfeec, 0xfec8, 0xec80,
    0xc800, 0xffec, 0xfe80, 0xe800, 0xffe8, 0xff00, 0xfff0, 0xf000,
    0xf710, 0x008e, 0x7100, 0x08ce, 0x008c, 0x7310, 0x3100, 0x8cce,
    0x088c, 0x3110, 0x6666, 0x366c, 0x17e8, 0x0ff0, 0x718e, 0x399c,
    0xaaaa, 0xf0f0, 0x5a5a, 0x33cc, 0x3c3c, 0x55aa, 0x9696, 0xa55a,
    0x73ce, 0x13c8, 0x324c, 0x3bdc, 0x6996, 0xc33c, 0x9966, 0x0660,
    0x0272, 0x04e4, 0x4e40, 0x2720, 0xc936, 0x936c, 0x39c6, 0x639c,
    0x9336, 0x9cc6, 0x817e, 0xe718, 0xccf0, 0x0fcc, 0x7744, 0xee22,
];

/// The 64 three-subset partitions: two bits a texel.
#[rustfmt::skip]
const SPLIT3: [u32; 64] = [
    0xaa685050, 0x6a5a5040, 0x5a5a4200, 0x5450a0a8, 0xa5a50000, 0xa0a05050, 0x5555a0a0, 0x5a5a5050,
    0xaa550000, 0xaa555500, 0xaaaa5500, 0x90909090, 0x94949494, 0xa4a4a4a4, 0xa9a59450, 0x2a0a4250,
    0xa5945040, 0x0a425054, 0xa5a5a500, 0x55a0a0a0, 0xa8a85454, 0x6a6a4040, 0xa4a45000, 0x1a1a0500,
    0x0050a4a4, 0xaaa59090, 0x14696914, 0x69691400, 0xa08585a0, 0xaa821414, 0x50a4a450, 0x6a5a0200,
    0xa9a58000, 0x5090a0a8, 0xa8a09050, 0x24242424, 0x00aa5500, 0x24924924, 0x24499224, 0x50a50a50,
    0x500aa550, 0xaaaa4444, 0x66660000, 0xa5a0a5a0, 0x50a050a0, 0x69286928, 0x44aaaa44, 0x66666600,
    0xaa444444, 0x54a854a8, 0x95809580, 0x96969600, 0xa85454a8, 0x80959580, 0xaa141414, 0x96960000,
    0xaaaa1414, 0xa05050a0, 0xa0a5a5a0, 0x96000000, 0x40804080, 0xa9a8a9a8, 0xaaaaaa44, 0x2a4a5254,
];

/// The texel of each partition whose index is a bit short: the second of two
/// subsets, then the second and third of three.
#[rustfmt::skip]
const ANCHOR2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
    15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
    15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6,
    6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];
#[rustfmt::skip]
const ANCHOR3_SECOND: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3,
    3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15,
    8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15,
    3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
];
#[rustfmt::skip]
const ANCHOR3_THIRD: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8,
    15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
    15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8,
    15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

/// Subsets, partition bits, rotation bits, index selection bits, colour
/// bits, alpha bits, endpoint p-bits, shared p-bits, index bits and second
/// index bits of each mode.
const MODES: [[u32; 10]; 8] = [
    [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
    [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
    [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
    [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
    [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
    [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
    [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
    [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
];

fn weight(bits: u32, i: u32) -> u32 {
    const W2: [u32; 4] = [0, 21, 43, 64];
    const W3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
    const W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
    match bits {
        2 => W2[i as usize],
        3 => W3[i as usize],
        _ => W4[i as usize],
    }
}

/// The 16 texels of one block, row by row, as RGBA.
pub fn decode(block: &[u8; 16]) -> [[u8; 4]; 16] {
    let bits = u128::from_le_bytes(*block);
    let mode = bits.trailing_zeros();
    let mut out = [[0; 4]; 16];
    if mode > 7 {
        return out;
    }
    let mut at = mode + 1;
    let mut take = |n: u32| {
        let v = ((bits >> at) & ((1u128 << n) - 1)) as u32;
        at += n;
        v
    };
    let [ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2] = MODES[mode as usize];
    let partition = take(pb) as usize;
    let rotation = take(rb);
    let selector = take(isb);
    let ends = ns as usize * 2;
    let mut e = [[0u32; 4]; 6];
    for c in 0..3 {
        for end in e.iter_mut().take(ends) {
            end[c] = take(cb);
        }
    }
    for end in e.iter_mut().take(ends) {
        end[3] = take(ab);
    }
    let mut p = [0u32; 6];
    if epb == 1 {
        for v in p.iter_mut().take(ends) {
            *v = take(1);
        }
    } else if spb == 1 {
        for s in 0..ns as usize {
            let v = take(1);
            p[2 * s] = v;
            p[2 * s + 1] = v;
        }
    }
    let extra = epb | spb;
    for (k, end) in e.iter_mut().take(ends).enumerate() {
        for (c, value) in end.iter_mut().enumerate() {
            let width = if c == 3 { ab } else { cb };
            if width == 0 {
                *value = 255;
                continue;
            }
            let v = if extra == 1 {
                (*value << 1) | p[k]
            } else {
                *value
            };
            let width = width + extra;
            let v = v << (8 - width);
            *value = v | (v >> width);
        }
    }
    let subset = |t: usize| match ns {
        2 => usize::from((SPLIT2[partition] >> t) & 1),
        3 => ((SPLIT3[partition] >> (2 * t)) & 3) as usize,
        _ => 0,
    };
    let anchor = |t: usize| {
        t == 0
            || (ns == 2 && t == usize::from(ANCHOR2[partition]))
            || (ns == 3
                && (t == usize::from(ANCHOR3_SECOND[partition])
                    || t == usize::from(ANCHOR3_THIRD[partition])))
    };
    let mut first = [0u32; 16];
    for (t, i) in first.iter_mut().enumerate() {
        *i = take(ib - u32::from(anchor(t)));
    }
    let mut second = first;
    if ib2 > 0 {
        for (t, i) in second.iter_mut().enumerate() {
            *i = take(ib2 - u32::from(t == 0));
        }
    }
    for (t, texel) in out.iter_mut().enumerate() {
        let s = subset(t);
        let (lo, hi) = (e[2 * s], e[2 * s + 1]);
        let mix = |c: usize, w: u32| (((64 - w) * lo[c] + w * hi[c] + 32) >> 6) as u8;
        let (colour, alpha) = if ib2 == 0 {
            let w = weight(ib, first[t]);
            (w, w)
        } else if selector == 0 {
            (weight(ib, first[t]), weight(ib2, second[t]))
        } else {
            (weight(ib2, second[t]), weight(ib, first[t]))
        };
        *texel = [
            mix(0, colour),
            mix(1, colour),
            mix(2, colour),
            mix(3, alpha),
        ];
        if rotation > 0 {
            texel.swap(3, rotation as usize - 1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blocks of two flat colours, laid out many ways so the encoder reaches
    /// for its partitions, come back close to what went in.
    #[test]
    fn what_the_packs_encoder_writes_reads_back() {
        let settings = intel_tex_2::bc7::alpha_slow_settings();
        let mut worst = 0;
        for n in 0..512u32 {
            let mask = n.wrapping_mul(40_503) as u16;
            let mut rgba = Vec::new();
            for t in 0..16 {
                let two = (mask >> t) & 1 == 1;
                rgba.extend_from_slice(if two {
                    &[200, 40, 30, 255]
                } else {
                    &[20, 120, 220, 0]
                });
            }
            let surface = intel_tex_2::RgbaSurface {
                data: &rgba,
                width: 4,
                height: 4,
                stride: 16,
            };
            let bytes = intel_tex_2::bc7::compress_blocks(&settings, &surface);
            let out = decode(bytes[..16].try_into().unwrap());
            for (a, b) in out.iter().flatten().zip(&rgba) {
                worst = worst.max(a.abs_diff(*b));
            }
        }
        assert!(worst <= 8, "{worst}");
    }
}
