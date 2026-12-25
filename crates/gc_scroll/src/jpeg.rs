//! Writing a picture as a JPEG file (baseline, colour at full detail): the
//! paper's grain makes a PNG of a scroll some 30 MB, too much to send to
//! anyone.

/// The order coefficients are written in: the smooth ones first.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The standard's example tables (annex K): how coarsely each coefficient is
/// kept at quality 50, for brightness and for colour.
const COARSE: [[u8; 64]; 2] = [
    [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
        56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81,
        104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
    ],
    [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
        99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ],
];

/// How many codes there are of each length, 1 to 16 bits, for the first
/// coefficient of a block (its mean) and the rest.
const MEAN_LENGTHS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const MEAN_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const REST_LENGTHS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const REST_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

/// The code of every value, and its length in bits.
fn codes(lengths: &[u8; 16], values: &[u8]) -> [(u16, u8); 256] {
    let mut out = [(0, 0); 256];
    let (mut code, mut k) = (0u32, 0);
    for (len, &n) in (1..).zip(lengths) {
        for _ in 0..n {
            out[usize::from(values[k])] = (code as u16, len);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

struct Bits {
    out: Vec<u8>,
    held: u32,
    count: u32,
}

impl Bits {
    fn put(&mut self, bits: u32, len: u8) {
        self.held = self.held << len | bits;
        self.count += u32::from(len);
        while self.count >= 8 {
            self.count -= 8;
            let b = (self.held >> self.count) as u8;
            self.out.push(b);
            if b == 0xff {
                // A marker otherwise.
                self.out.push(0);
            }
        }
        self.held &= (1 << self.count) - 1;
    }

    /// A number as its size, coded, and then its bits.
    fn number(&mut self, codes: &[(u16, u8); 256], zeros: u8, v: i32) {
        let size = (32 - v.unsigned_abs().leading_zeros()) as u8;
        let (code, len) = codes[usize::from(zeros << 4 | size)];
        self.put(u32::from(code), len);
        let bits = if v < 0 { v - 1 } else { v };
        self.put(bits as u32 & ((1 << size) - 1), size);
    }
}

/// The waves of a block of 8 by 8 samples, `cos[u][x]` being the scaled
/// cosines.
fn waves(block: &[f32; 64], cos: &[[f32; 8]; 8]) -> [f32; 64] {
    let mut half = [0.0; 64];
    for y in 0..8 {
        for u in 0..8 {
            half[y * 8 + u] = (0..8).map(|x| block[y * 8 + x] * cos[u][x]).sum();
        }
    }
    let mut out = [0.0; 64];
    for v in 0..8 {
        for u in 0..8 {
            out[v * 8 + u] = (0..8).map(|y| half[y * 8 + u] * cos[v][y]).sum();
        }
    }
    out
}

/// `rgb` (`width` pixels to a row) as a JPEG file of `quality` 1 to 100.
/// `None` if it is empty or too large for the format (65,535 a side).
pub fn encode(rgb: &[[u8; 3]], width: usize, quality: u8) -> Option<Vec<u8>> {
    let height = rgb.len().checked_div(width)?;
    let (w16, h16) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
    if height == 0 {
        return None;
    }
    let q = i32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let coarse = COARSE.map(|t| t.map(|v| ((i32::from(v) * scale + 50) / 100).clamp(1, 255) as u8));
    let mut out = vec![0xff, 0xd8];
    let mut part = |marker: u8, body: &[u8]| {
        out.extend([0xff, marker]);
        out.extend((body.len() as u16 + 2).to_be_bytes());
        out.extend(body);
    };
    part(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    for (id, t) in (0..).zip(&coarse) {
        let mut body = vec![id];
        body.extend(ZIGZAG.map(|k| t[usize::from(k)]));
        part(0xdb, &body);
    }
    let mut frame = vec![8];
    frame.extend(h16.to_be_bytes());
    frame.extend(w16.to_be_bytes());
    // Three parts, none thinned out: brightness, and two of colour.
    frame.extend([3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    part(0xc0, &frame);
    // One pair of code tables for all three.
    for (id, lengths, values) in [
        (0x00, &MEAN_LENGTHS, &MEAN_VALUES[..]),
        (0x10, &REST_LENGTHS, &REST_VALUES[..]),
    ] {
        let mut body = vec![id];
        body.extend(lengths);
        body.extend(values);
        part(0xc4, &body);
    }
    part(0xda, &[3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);

    let cos: [[f32; 8]; 8] = std::array::from_fn(|u| {
        std::array::from_fn(|x| {
            let k = if u == 0 { 0.125f32.sqrt() } else { 0.5 };
            k * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos()
        })
    });
    let mean = codes(&MEAN_LENGTHS, &MEAN_VALUES);
    let rest = codes(&REST_LENGTHS, &REST_VALUES);
    let mut bits = Bits {
        out,
        held: 0,
        count: 0,
    };
    let mut last = [0i32; 3];
    for by in (0..height).step_by(8) {
        for bx in (0..width).step_by(8) {
            let mut parts = [[0.0f32; 64]; 3];
            let [light, blue, red] = &mut parts;
            for (k, ((light, blue), red)) in light.iter_mut().zip(blue).zip(red).enumerate() {
                let x = (bx + k % 8).min(width - 1);
                let y = (by + k / 8).min(height - 1);
                let [r, g, b] = rgb[y * width + x].map(f32::from);
                *light = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                *blue = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
                *red = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
            }
            for (p, block) in parts.iter().enumerate() {
                let table = &coarse[usize::from(p > 0)];
                let f = waves(block, &cos);
                let kept = ZIGZAG.map(|k| {
                    let k = usize::from(k);
                    (f[k] / f32::from(table[k])).round() as i32
                });
                bits.number(&mean, 0, kept[0] - last[p]);
                last[p] = kept[0];
                let end = kept.iter().rposition(|&v| v != 0).unwrap_or(0);
                let mut zeros = 0;
                for &v in kept.iter().take(end + 1).skip(1) {
                    if v == 0 {
                        zeros += 1;
                        continue;
                    }
                    while zeros > 15 {
                        let (code, len) = rest[0xf0];
                        bits.put(u32::from(code), len);
                        zeros -= 16;
                    }
                    bits.number(&rest, zeros, v);
                    zeros = 0;
                }
                if end < 63 {
                    let (code, len) = rest[0];
                    bits.put(u32::from(code), len);
                }
            }
        }
    }
    // Ones to the end of the byte.
    bits.put(0x7f, 7);
    let mut out = bits.out;
    out.extend([0xff, 0xd9]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_short_enough_and_its_own() {
        for (lengths, values) in [
            (&MEAN_LENGTHS, &MEAN_VALUES[..]),
            (&REST_LENGTHS, &REST_VALUES[..]),
        ] {
            assert_eq!(
                lengths.iter().map(|&n| usize::from(n)).sum::<usize>(),
                values.len()
            );
            let all = codes(lengths, values);
            let used: Vec<_> = values.iter().map(|&v| all[usize::from(v)]).collect();
            for (k, &(a, la)) in used.iter().enumerate() {
                assert!((1..=16).contains(&la));
                for &(b, lb) in &used[k + 1..] {
                    // None is the start of another.
                    let len = la.min(lb);
                    assert_ne!(a >> (la - len), b >> (lb - len));
                }
            }
        }
    }

    #[test]
    fn a_file_is_a_file_of_its_size() {
        let rgb: Vec<[u8; 3]> = (0..20 * 13).map(|k| [k as u8, 90, 200]).collect();
        let file = encode(&rgb, 20, 90).expect("a file");
        assert_eq!(file[..2], [0xff, 0xd8]);
        assert_eq!(file[file.len() - 2..], [0xff, 0xd9]);
        let at = file
            .windows(2)
            .position(|w| w == [0xff, 0xc0])
            .expect("a frame");
        assert_eq!(file[at + 5..at + 9], [0, 13, 0, 20]);
        assert!(encode(&[], 20, 90).is_none());
        assert!(encode(&rgb, 0, 90).is_none());
    }
}
