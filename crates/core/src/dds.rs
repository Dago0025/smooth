//! Textures of games (DDS). Windows reads only the oldest three of their packings, and only in sizes that divide by four,
//! so they are read here: all block formats (`BC1` to `BC7`) and what is written out pixel by pixel.

/// The first picture of a texture, premultiplied BGRA, and what else is in there.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
    /// The size of the whole, of which the picture may be a smaller copy.
    pub full: (u32, u32),
    /// `BC3 (DXT5)`, `BGRA8`.
    pub format: String,
    /// How many sizes it is there in.
    pub mips: u32,
    pub cube: bool,
    /// Layers of an array or slices of a volume.
    pub layers: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pack {
    Bc1,
    Bc2,
    Bc3,
    Bc4(bool),
    Bc5(bool),
    Bc6(bool),
    Bc7,
    /// Bits of a pixel, and which of them are red, green, blue and alpha.
    Bits(u32, [u32; 4]),
    /// One value for grey, and maybe alpha.
    Grey(u32, [u32; 2]),
    /// How many numbers of 16 bits: whole ones or halves.
    Short(u32),
    Half(u32),
    Float(u32),
}
use Pack::*;

impl Pack {
    /// Bytes of a block of 4×4.
    fn block(self) -> Option<usize> {
        match self {
            Bc1 | Bc4(_) => Some(8),
            Bc2 | Bc3 | Bc5(_) | Bc6(_) | Bc7 => Some(16),
            _ => None,
        }
    }
    /// Bytes of a pixel.
    fn pixel(self) -> usize {
        match self {
            Bits(n, _) | Grey(n, _) => n as usize / 8,
            Short(n) | Half(n) => n as usize * 2,
            Float(n) => n as usize * 4,
            _ => 0,
        }
    }
    /// Bytes of a picture.
    fn size(self, w: u32, h: u32) -> usize {
        let (w, h) = (w as usize, h as usize);
        match self.block() {
            Some(b) => w.div_ceil(4) * h.div_ceil(4) * b,
            None => w * h * self.pixel(),
        }
    }
}

const RGBA: [u32; 4] = [0xff, 0xff00, 0xff_0000, 0xff00_0000];
const BGRA: [u32; 4] = [0xff_0000, 0xff00, 0xff, 0xff00_0000];

/// By the numbers of DXGI.
fn modern(n: u32) -> Option<(Pack, &'static str)> {
    Some(match n {
        2 => (Float(4), "RGBA32F"),
        10 => (Half(4), "RGBA16F"),
        11 => (Short(4), "RGBA16"),
        16 => (Float(2), "RG32F"),
        24 => (Bits(32, [0x3ff, 0xf_fc00, 0x3ff0_0000, 0xc000_0000]), "RGB10A2"),
        27..=29 => (Bits(32, RGBA), "RGBA8"),
        34 => (Half(2), "RG16F"),
        35 => (Short(2), "RG16"),
        41 => (Float(1), "R32F"),
        48 | 49 => (Bits(16, [0xff, 0xff00, 0, 0]), "RG8"),
        54 => (Half(1), "R16F"),
        56 => (Short(1), "R16"),
        60 | 61 => (Grey(8, [0xff, 0]), "R8"),
        65 => (Grey(8, [0xff, 0]), "A8"),
        70..=72 => (Bc1, "BC1 (DXT1)"),
        73..=75 => (Bc2, "BC2 (DXT3)"),
        76..=78 => (Bc3, "BC3 (DXT5)"),
        79 | 80 => (Bc4(false), "BC4"),
        81 => (Bc4(true), "BC4"),
        82 | 83 => (Bc5(false), "BC5"),
        84 => (Bc5(true), "BC5"),
        85 => (Bits(16, [0xf800, 0x7e0, 0x1f, 0]), "B5G6R5"),
        86 => (Bits(16, [0x7c00, 0x3e0, 0x1f, 0x8000]), "BGR5A1"),
        87 | 90 | 91 => (Bits(32, BGRA), "BGRA8"),
        88 | 92 | 93 => (Bits(32, [BGRA[0], BGRA[1], BGRA[2], 0]), "BGRX8"),
        94 | 95 => (Bc6(false), "BC6H"),
        96 => (Bc6(true), "BC6H"),
        97..=99 => (Bc7, "BC7"),
        115 => (Bits(16, [0xf00, 0xf0, 0xf, 0xf000]), "BGRA4"),
        _ => return None,
    })
}
/// By four letters, or by a number of Direct3D 9 in their place. Also whether the colours are multiplied with alpha already.
fn old(code: &[u8]) -> Option<(Pack, &'static str, bool)> {
    let (p, n) = match code {
        b"DXT1" => modern(71)?,
        b"DXT2" => return Some((Bc2, "DXT2", true)),
        b"DXT3" => modern(74)?,
        b"DXT4" => return Some((Bc3, "DXT4", true)),
        b"DXT5" | b"RXGB" => modern(77)?,
        b"ATI1" | b"BC4U" => modern(80)?,
        b"BC4S" => modern(81)?,
        b"ATI2" | b"BC5U" => modern(83)?,
        b"BC5S" => modern(84)?,
        [36, 0, 0, 0] => modern(11)?,
        [111, 0, 0, 0] => modern(54)?,
        [112, 0, 0, 0] => modern(34)?,
        [113, 0, 0, 0] => modern(10)?,
        [114, 0, 0, 0] => modern(41)?,
        [115, 0, 0, 0] => modern(16)?,
        [116, 0, 0, 0] => modern(2)?,
        _ => return None,
    };
    Some((p, n, false))
}
/// What it is by its bits.
fn plain(flags: u32, bits: u32, m: [u32; 4]) -> Option<(Pack, String)> {
    if !matches!(bits, 8 | 16 | 24 | 32) {
        return None;
    }
    let alpha = if flags & 1 != 0 { m[3] } else { 0 };
    if flags & 0x2_0000 != 0 {
        return Some((Grey(bits, [m[0], alpha]), format!("L{}{}", m[0].count_ones(), if alpha != 0 { "A" } else { "" })));
    }
    if flags & 2 != 0 {
        // Nothing but alpha; as grey it can be seen.
        return Some((Grey(bits, [m[3], 0]), "A8".into()));
    }
    let m = [m[0], m[1], m[2], alpha];
    if flags & 0x40 == 0 || m[..3] == [0; 3] {
        return None;
    }
    // From the lowest bits up, as they are in the file.
    let mut names: Vec<(u32, char)> = m.iter().zip("RGBA".chars()).filter(|(m, _)| **m != 0).map(|(m, c)| (m.trailing_zeros(), c)).collect();
    names.sort_unstable();
    let name: String = names.iter().map(|n| n.1).collect();
    let even = m.iter().filter(|m| **m != 0).all(|m| m.count_ones() == 8);
    Some((Bits(bits, m), if even { format!("{name}8") } else { format!("{name} {bits} bit") }))
}

/// How large a side may be. No graphics card takes more.
const SIDE: u32 = 16384;

/// `max`: a longer side than this is not needed, so a smaller copy in the file is used, or one is made.
pub fn read(b: &[u8], max: u32) -> Option<Texture> {
    let at = |i: usize| b.get(i..i + 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    if !b.starts_with(b"DDS ") || at(4)? != 124 {
        return None;
    }
    let (h, w, depth, mips) = (at(12)?, at(16)?, at(24)?, at(28)?.max(1));
    let (flags, code, bits, caps) = (at(80)?, b.get(84..88)?, at(88)?, at(112)?);
    if w == 0 || h == 0 || w > SIDE || h > SIDE {
        return None;
    }
    let (mut start, mut cube, mut done) = (128, caps & 0x200 != 0, false);
    let mut layers = if caps & 0x20_0000 != 0 { depth.max(1) } else { 1 };
    let (pack, format) = if flags & 4 != 0 && code == b"DX10" {
        start = 148;
        cube = at(136)? & 4 != 0;
        layers = layers.max(at(140)?);
        done = at(144)? & 7 == 2;
        let (p, n) = modern(at(128)?)?;
        (p, n.to_string())
    } else if flags & 4 != 0 {
        let (p, n, d) = old(code)?;
        done = d;
        (p, n.into())
    } else {
        plain(flags, bits, [at(92)?, at(96)?, at(100)?, at(104)?])?
    };
    // The largest copy that is not too large.
    let (mut lw, mut lh, mut ld) = (w, h, if caps & 0x20_0000 != 0 { depth.max(1) } else { 1 });
    for _ in 1..mips.min(16) {
        let next = start + pack.size(lw, lh) * ld as usize;
        if lw.max(lh) <= max.max(1) || next >= b.len() {
            break;
        }
        (lw, lh, ld, start) = ((lw / 2).max(1), (lh / 2).max(1), (ld / 2).max(1), next);
    }
    let data = b.get(start..).filter(|d| !d.is_empty())?;
    let mut out = Shrink::new(lw, lh, lw.max(lh).div_ceil(max.max(1)));
    match pack.block() {
        Some(n) => blocks(pack, n, data, lw, lh, &mut out),
        None => pixels(pack, data, lw, lh, &mut out),
    }
    let (w1, h1, mut rgba) = out.done();
    let px = rgba.as_chunks_mut::<4>().0;
    // Where alpha is nothing everywhere, it was not meant as such.
    let solid = px.iter().all(|p| p[3] == 0);
    for p in px {
        let a = if solid { 255 } else { p[3] as u32 };
        let m = |c: u8| if done || solid { c.min(a as u8) } else { ((c as u32 * a + 127) / 255) as u8 };
        *p = [m(p[2]), m(p[1]), m(p[0]), a as u8];
    }
    Some(Texture { w: w1, h: h1, bgra: rgba, full: (w, h), format, mips, cube, layers })
}

/// Takes rows of RGBA and keeps their average over squares of `k`.
struct Shrink {
    w: usize,
    k: usize,
    out: Vec<u8>,
    sum: Vec<u32>,
    /// Rows in `sum`.
    rows: usize,
    left: usize,
}
impl Shrink {
    fn new(w: u32, h: u32, k: u32) -> Self {
        let (w, k) = (w as usize, k.max(1) as usize);
        let wide = w.div_ceil(k);
        Shrink { w, k, out: Vec::with_capacity(wide * (h as usize).div_ceil(k) * 4), sum: vec![0; wide * 4], rows: 0, left: h as usize }
    }
    fn row(&mut self, r: &[u8]) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        if self.k == 1 {
            self.out.extend_from_slice(&r[..self.w * 4]);
            return;
        }
        for (i, p) in r[..self.w * 4].as_chunks::<4>().0.iter().enumerate() {
            for (s, v) in self.sum[i / self.k * 4..][..4].iter_mut().zip(p) {
                *s += *v as u32;
            }
        }
        self.rows += 1;
        if self.rows == self.k || self.left == 0 {
            for i in 0..self.sum.len() / 4 {
                let n = (self.k.min(self.w - i * self.k) * self.rows) as u32;
                self.out.extend(self.sum[i * 4..][..4].iter().map(|s| (s / n) as u8));
            }
            self.sum.fill(0);
            self.rows = 0;
        }
    }
    fn done(mut self) -> (u32, u32, Vec<u8>) {
        // What a file that ends too early does not have stays empty.
        let none = vec![0; self.w * 4];
        while self.left > 0 {
            self.row(&none);
        }
        let w = self.w.div_ceil(self.k);
        (w as u32, (self.out.len() / 4 / w) as u32, self.out)
    }
}

fn blocks(pack: Pack, n: usize, data: &[u8], w: u32, h: u32, out: &mut Shrink) {
    let wide = (w as usize).div_ceil(4);
    let pitch = wide * 16;
    let mut four = vec![0u8; pitch * 4];
    for line in data.chunks(wide * n).take((h as usize).div_ceil(4)) {
        four.fill(0);
        for (i, b) in line.chunks_exact(n).enumerate() {
            let to = &mut four[i * 16..];
            let mut set = |j: usize, p: [u8; 4]| to[j / 4 * pitch + j % 4 * 4..][..4].copy_from_slice(&p);
            match pack {
                Bc1 => bcdec_rs::bc1(b, to, pitch),
                Bc2 => bcdec_rs::bc2(b, to, pitch),
                Bc3 => bcdec_rs::bc3(b, to, pitch),
                Bc7 => bcdec_rs::bc7(b, to, pitch),
                Bc4(signed) => {
                    let mut v = [0f32; 16];
                    bcdec_rs::bc4_float(b, &mut v, 4, signed);
                    for (j, v) in v.iter().enumerate() {
                        let g = byte(if signed { v * 0.5 + 0.5 } else { *v });
                        set(j, [g, g, g, 255]);
                    }
                }
                Bc5(signed) => {
                    let mut v = [0f32; 32];
                    bcdec_rs::bc5_float(b, &mut v, 8, signed);
                    for (j, v) in v.as_chunks::<2>().0.iter().enumerate() {
                        let [x, y] = if signed { *v } else { v.map(|v| v * 2.0 - 1.0) };
                        // Two sides of a direction; the third follows from them.
                        let z = (1.0 - x * x - y * y).max(0.0).sqrt();
                        set(j, [byte(x * 0.5 + 0.5), byte(y * 0.5 + 0.5), byte(z * 0.5 + 0.5), 255]);
                    }
                }
                Bc6(signed) => {
                    let mut v = [0f32; 48];
                    bcdec_rs::bc6h_float(b, &mut v, 12, signed);
                    for (j, v) in v.as_chunks::<3>().0.iter().enumerate() {
                        set(j, [light(v[0]), light(v[1]), light(v[2]), 255]);
                    }
                }
                _ => {}
            }
        }
        for r in four.chunks(pitch) {
            out.row(r);
        }
    }
}

fn pixels(pack: Pack, data: &[u8], w: u32, h: u32, out: &mut Shrink) {
    let n = pack.pixel();
    let mut row = vec![0u8; w as usize * 4];
    // The part of a number that belongs to one colour, as a byte.
    let part = |v: u32, m: u32| if m == 0 { None } else { Some((((v & m) >> m.trailing_zeros()) as u64 * 255 / (m >> m.trailing_zeros()) as u64) as u8) };
    for line in data.chunks(w as usize * n).take(h as usize) {
        row.fill(0);
        for (b, to) in line.chunks_exact(n).zip(row.as_chunks_mut::<4>().0) {
            let short = |i: usize| u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]);
            let whole = || b.iter().rev().fold(0u32, |v, b| v << 8 | *b as u32);
            // One number is grey, and two leave blue empty.
            let some = |n: u32, f: &dyn Fn(usize) -> u8, alpha: &dyn Fn(usize) -> u8| match n {
                1 => [f(0), f(0), f(0), 255],
                2 => [f(0), f(1), 0, 255],
                _ => [f(0), f(1), f(2), alpha(3)],
            };
            *to = match pack {
                Bits(_, m) => {
                    let v = whole();
                    [part(v, m[0]).unwrap_or(0), part(v, m[1]).unwrap_or(0), part(v, m[2]).unwrap_or(0), part(v, m[3]).unwrap_or(255)]
                }
                Grey(_, m) => {
                    let v = whole();
                    let g = part(v, m[0]).unwrap_or(0);
                    [g, g, g, part(v, m[1]).unwrap_or(255)]
                }
                Short(n) => some(n, &|i| (short(i) >> 8) as u8, &|i| (short(i) >> 8) as u8),
                Half(n) => some(n, &|i| light(half(short(i))), &|i| byte(half(short(i)))),
                Float(n) => {
                    let f = |i: usize| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
                    some(n, &|i| light(f(i)), &|i| byte(f(i)))
                }
                _ => return,
            };
        }
        out.row(&row);
    }
}
fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}
/// Amounts of light, as a screen wants them. What is brighter than white is white.
fn light(v: f32) -> u8 {
    byte(if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 })
}
fn half(v: u16) -> f32 {
    let (sign, e, m) = (if v >> 15 == 1 { -1.0 } else { 1.0 }, (v >> 10 & 31) as i32, (v & 1023) as f32);
    sign * match e {
        0 => m * 2f32.powi(-24),
        31 if m > 0.0 => 0.0,
        31 => f32::INFINITY,
        _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(clippy::too_many_arguments)]
    fn file(w: u32, h: u32, mips: u32, flags: u32, code: &[u8; 4], bits: u32, masks: [u32; 4], data: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        let mut put = |i: usize, v: u32| b[i..i + 4].copy_from_slice(&v.to_le_bytes());
        put(4, 124);
        put(12, h);
        put(16, w);
        put(28, mips);
        put(76, 32);
        put(80, flags);
        put(88, bits);
        for (i, m) in masks.into_iter().enumerate() {
            put(92 + i * 4, m);
        }
        b[..4].copy_from_slice(b"DDS ");
        b[84..88].copy_from_slice(code);
        b.extend_from_slice(data);
        b
    }
    fn dx10(w: u32, h: u32, format: u32, data: &[u8]) -> Vec<u8> {
        let mut more = vec![];
        for v in [format, 3, 0, 1, 0] {
            more.extend(v.to_le_bytes());
        }
        more.extend_from_slice(data);
        file(w, h, 1, 4, b"DX10", 0, [0; 4], &more)
    }
    /// Both colours of a block red, so all of it is.
    const RED: [u8; 8] = [0, 0xf8, 0, 0xf8, 0, 0, 0, 0];

    #[test]
    fn blocks_of_any_size() {
        // 6×5 is no multiple of four, which Windows refuses.
        let t = read(&file(6, 5, 1, 4, b"DXT1", 0, [0; 4], &RED.repeat(4)), 4096).unwrap();
        assert_eq!((t.w, t.h, t.full, t.format.as_str()), (6, 5, (6, 5), "BC1 (DXT1)"));
        assert!(t.bgra.as_chunks::<4>().0.iter().all(|p| *p == [0, 0, 255, 255]));
        // DXT5 with alpha 128 everywhere.
        let b = [&[128, 128, 0, 0, 0, 0, 0, 0][..], &RED].concat();
        for f in [file(4, 4, 1, 4, b"DXT5", 0, [0; 4], &b), dx10(4, 4, 77, &b)] {
            let t = read(&f, 4096).unwrap();
            assert_eq!((t.format.as_str(), &t.bgra[..4]), ("BC3 (DXT5)", &[0, 0, 128, 128][..]));
        }
        // A direction straight up.
        let t = read(&dx10(4, 4, 83, &[128, 128, 0, 0, 0, 0, 0, 0].repeat(2)), 4096).unwrap();
        assert_eq!((t.bgra[0], t.bgra[3]), (255, 255));
        assert!(t.bgra[1].abs_diff(128) < 2 && t.bgra[2].abs_diff(128) < 2);
    }
    #[test]
    fn the_newest_blocks() {
        // BC7, mode 6: both ends the same colour, 7 bits each and one more for all.
        let (mut v, mut at) = (0u128, 0);
        let mut put = |x: u128, n: u32| {
            v |= x << at;
            at += n;
        };
        put(1 << 6, 7);
        for c in [100u128, 100, 50, 50, 10, 10, 127, 127] {
            put(c, 7);
        }
        put(1, 1);
        put(1, 1);
        let t = read(&dx10(4, 4, 98, &v.to_le_bytes()), 4096).unwrap();
        assert_eq!((t.format.as_str(), &t.bgra[..4]), ("BC7", &[21, 101, 201, 255][..]));
        // BC6H is there too, and an empty block is black.
        let t = read(&dx10(4, 4, 95, &[0; 16]), 4096).unwrap();
        assert_eq!(&t.bgra[..4], &[0, 0, 0, 255]);
    }
    #[test]
    fn pixel_by_pixel() {
        let t = read(&file(2, 1, 1, 0x41, &[0; 4], 32, BGRA, &[10, 20, 30, 255, 200, 200, 200, 0]), 4096).unwrap();
        assert_eq!((t.format.as_str(), t.bgra), ("BGRA8", vec![10, 20, 30, 255, 0, 0, 0, 0]));
        // No alpha: three bytes, or five and six bits.
        let t = read(&file(1, 1, 1, 0x40, &[0; 4], 24, [0xff_0000, 0xff00, 0xff, 0], &[1, 2, 3]), 4096).unwrap();
        assert_eq!((t.format.as_str(), t.bgra), ("BGR8", vec![1, 2, 3, 255]));
        let t = read(&file(1, 1, 1, 0x40, &[0; 4], 16, [0xf800, 0x7e0, 0x1f, 0], &[0xe0, 0x07]), 4096).unwrap();
        assert_eq!(t.bgra, vec![0, 255, 0, 255]);
        let t = read(&file(1, 1, 1, 0x2_0000, &[0; 4], 8, [0xff, 0, 0, 0], &[77]), 4096).unwrap();
        assert_eq!((t.format.as_str(), t.bgra), ("L8", vec![77, 77, 77, 255]));
        // Halves: 1.0, 0.0, 2.0 and alpha 0.5.
        let t = read(&file(1, 1, 1, 4, &[113, 0, 0, 0], 0, [0; 4], &[0, 0x3c, 0, 0, 0, 0x40, 0, 0x38]), 4096).unwrap();
        assert_eq!((t.format.as_str(), t.bgra), ("RGBA16F", vec![128, 0, 128, 128]));
    }
    #[test]
    fn alpha_that_says_nothing() {
        let t = read(&file(1, 1, 1, 0x41, &[0; 4], 32, BGRA, &[10, 20, 30, 0]), 4096).unwrap();
        assert_eq!(t.bgra, vec![10, 20, 30, 255]);
    }
    #[test]
    fn large_ones() {
        // 16×16 red, then 8×8 of another colour.
        let blue = [0x1f, 0, 0x1f, 0, 0, 0, 0, 0];
        let b = file(16, 16, 2, 4, b"DXT1", 0, [0; 4], &[RED.repeat(16), blue.repeat(4)].concat());
        let t = read(&b, 8).unwrap();
        assert_eq!((t.w, t.h, t.full, t.mips, &t.bgra[..4]), (8, 8, (16, 16), 2, &[255, 0, 0, 255][..]));
        // Without a smaller copy one is made; the last square is not a whole one.
        let v: Vec<u8> = (0..5).flat_map(|i| [i * 10, 0, 0]).collect();
        let t = read(&file(5, 1, 1, 0x40, &[0; 4], 24, [0xff_0000, 0xff00, 0xff, 0], &v), 3).unwrap();
        assert_eq!((t.w, t.h, t.bgra), (3, 1, vec![5, 0, 0, 255, 25, 0, 0, 255, 40, 0, 0, 255]));
    }
    #[test]
    fn broken_ones() {
        let whole = file(8, 8, 1, 4, b"DXT1", 0, [0; 4], &RED.repeat(4));
        assert!(read(&whole[..100], 4096).is_none() && read(&whole[..128], 4096).is_none() && read(b"DDS ", 4096).is_none());
        // What is there is shown.
        let t = read(&whole[..128 + 20], 4096).unwrap();
        assert_eq!((t.h, &t.bgra[..4], &t.bgra[t.bgra.len() - 4..]), (8, &[0, 0, 255, 255][..], &[0; 4][..]));
        assert!(read(&file(1, 1, 1, 4, b"WHAT", 0, [0; 4], &[0; 64]), 4096).is_none());
        assert!(read(&file(u32::MAX, 4, 1, 4, b"DXT1", 0, [0; 4], &[0; 64]), 4096).is_none());
        assert!(read(&file(1, 1, 1, 0x40, &[0; 4], 0, [0; 4], &[0; 64]), 4096).is_none());
    }
}
