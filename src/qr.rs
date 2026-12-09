//! Giải mã QR Code từ ảnh chụp màn hình — tự viết, không dùng crate ngoài.
//!
//! Phạm vi: mã QR thường (version 1–40), ảnh phẳng (chụp màn hình, ảnh, PDF) —
//! cho phép xoay/co giãn đều (affine) nhưng không xử lý méo phối cảnh như ảnh camera.
//! Có sửa lỗi Reed–Solomon nên chịu được vài module bị nhiễu do khử răng cưa.

// ---------- Bảng thông số chuẩn ISO/IEC 18004 (index = version, cột = L, M, Q, H) ----------

const ECC_PER_BLOCK: [[u8; 41]; 4] = [
    [
        0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28,
        30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28,
        28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    ],
    [
        0, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30,
        30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        0, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
];

const NUM_BLOCKS: [[u8; 41]; 4] = [
    [
        0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13,
        14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25,
    ],
    [
        0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21,
        23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
    ],
    [
        0, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29,
        34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68,
    ],
    [
        0, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32,
        35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81,
    ],
];

/// Thứ tự hàng trong 2 bảng trên.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ecl {
    L = 0,
    M = 1,
    Q = 2,
    H = 3,
}

impl Ecl {
    /// 2 bit trong format info: L=01, M=00, Q=11, H=10.
    fn from_format_bits(b: u32) -> Ecl {
        match b & 3 {
            1 => Ecl::L,
            0 => Ecl::M,
            3 => Ecl::Q,
            _ => Ecl::H,
        }
    }
}

fn num_raw_data_modules(ver: usize) -> usize {
    let mut r = (16 * ver + 128) * ver + 64;
    if ver >= 2 {
        let na = ver / 7 + 2;
        r -= (25 * na - 10) * na - 55;
        if ver >= 7 {
            r -= 36;
        }
    }
    r
}

fn alignment_positions(ver: usize) -> Vec<usize> {
    if ver == 1 {
        return Vec::new();
    }
    let size = ver * 4 + 17;
    let na = ver / 7 + 2;
    let step = if ver == 32 {
        26
    } else {
        (ver * 4 + na * 2 + 1) / (na * 2 - 2) * 2
    };
    let mut v: Vec<usize> = (0..na - 1).map(|i| size - 7 - i * step).collect();
    v.push(6);
    v.reverse();
    v
}

// ---------- Format / version info (BCH) ----------

fn format_word(data: u32) -> u32 {
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    ((data << 10) | rem) ^ 0x5412
}

fn version_word(ver: u32) -> u32 {
    let mut rem = ver;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    (ver << 12) | rem
}

/// Giải format info (sửa tối đa 3 bit) → (mức sửa lỗi, mask).
fn decode_format(words: &[u32]) -> Option<(Ecl, u8)> {
    let mut best = (u32::MAX, 0u32);
    for data in 0..32u32 {
        let w = format_word(data);
        for &x in words {
            let d = (w ^ x).count_ones();
            if d < best.0 {
                best = (d, data);
            }
        }
    }
    (best.0 <= 3).then(|| (Ecl::from_format_bits(best.1 >> 3), (best.1 & 7) as u8))
}

// ---------- Ma trận module ----------

struct Grid {
    size: usize,
    dark: Vec<bool>,
}

impl Grid {
    fn get(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }
}

/// Đánh dấu các module chức năng (finder, timing, alignment, format, version).
fn function_map(ver: usize) -> Vec<bool> {
    let size = ver * 4 + 17;
    let mut f = vec![false; size * size];
    let mut set = |x: usize, y: usize| f[y * size + x] = true;
    for i in 0..size {
        set(6, i);
        set(i, 6);
    }
    for (cx, cy) in [(3i32, 3i32), (size as i32 - 4, 3), (3, size as i32 - 4)] {
        for dy in -4..=4 {
            for dx in -4..=4 {
                let (x, y) = (cx + dx, cy + dy);
                if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                    set(x as usize, y as usize);
                }
            }
        }
    }
    let al = alignment_positions(ver);
    let n = al.len();
    for i in 0..n {
        for j in 0..n {
            if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                continue;
            }
            for dy in 0..5 {
                for dx in 0..5 {
                    set(al[i] + dx - 2, al[j] + dy - 2);
                }
            }
        }
    }
    // Format info (2 bản) + dark module.
    for i in 0..9 {
        set(8, i);
        set(i, 8);
    }
    for i in 0..8 {
        set(size - 1 - i, 8);
        set(8, size - 1 - i);
    }
    if ver >= 7 {
        for i in 0..18 {
            let (a, b) = (size - 11 + i % 3, i / 3);
            set(a, b);
            set(b, a);
        }
    }
    f
}

fn read_format_words(g: &Grid) -> [u32; 2] {
    let s = g.size;
    let bit = |x: usize, y: usize, i: usize| (g.get(x, y) as u32) << i;
    let mut a = 0;
    for i in 0..6 {
        a |= bit(8, i, i);
    }
    a |= bit(8, 7, 6) | bit(8, 8, 7) | bit(7, 8, 8);
    for i in 9..15 {
        a |= bit(14 - i, 8, i);
    }
    let mut b = 0;
    for i in 0..8 {
        b |= bit(s - 1 - i, 8, i);
    }
    for i in 8..15 {
        b |= bit(8, s - 15 + i, i);
    }
    [a, b]
}

/// Version info đọc được có khớp `ver` không (sai tối đa 3 bit).
fn version_matches(g: &Grid, ver: usize) -> bool {
    let s = g.size;
    let (mut a, mut b) = (0u32, 0u32);
    for i in 0..18 {
        let (x, y) = (s - 11 + i % 3, i / 3);
        a |= (g.get(x, y) as u32) << i;
        b |= (g.get(y, x) as u32) << i;
    }
    let w = version_word(ver as u32);
    (w ^ a).count_ones() <= 3 || (w ^ b).count_ones() <= 3
}

fn mask_bit(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => (x / 3 + y / 2).is_multiple_of(2),
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3).is_multiple_of(2),
        _ => ((x + y) % 2 + x * y % 3).is_multiple_of(2),
    }
}

/// Đọc codeword theo đường zigzag từ phải sang trái.
fn read_codewords(g: &Grid, ver: usize, mask: u8) -> Vec<u8> {
    let size = g.size;
    let func = function_map(ver);
    let total = num_raw_data_modules(ver) / 8;
    let mut out = vec![0u8; total];
    let mut i = 0usize;
    let mut right = size as i32 - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for vert in 0..size {
            for j in 0..2 {
                let x = right as usize - j;
                let upward = (right + 1) & 2 == 0;
                let y = if upward { size - 1 - vert } else { vert };
                if func[y * size + x] || i >= total * 8 {
                    continue;
                }
                if g.get(x, y) ^ mask_bit(mask, x, y) {
                    out[i >> 3] |= 1 << (7 - (i & 7));
                }
                i += 1;
            }
        }
        right -= 2;
    }
    out
}

// ---------- Reed–Solomon trên GF(256), đa thức 0x11D ----------

struct Gf {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Gf {
    fn new() -> Self {
        let mut exp = [0u8; 512];
        let mut log = [0u8; 256];
        let mut x: u16 = 1;
        for (i, e) in exp.iter_mut().take(255).enumerate() {
            *e = x as u8;
            log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= 0x11D;
            }
        }
        for i in 255..512 {
            exp[i] = exp[i - 255];
        }
        Gf { exp, log }
    }
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }
    fn div(&self, a: u8, b: u8) -> u8 {
        if a == 0 {
            0
        } else {
            self.exp[(self.log[a as usize] as usize + 255 - self.log[b as usize] as usize) % 255]
        }
    }
    fn pow_a(&self, e: usize) -> u8 {
        self.exp[e % 255]
    }
    /// Giá trị đa thức (hệ số bậc thấp trước) tại x.
    fn eval_low(&self, p: &[u8], x: u8) -> u8 {
        let mut r = 0u8;
        for &c in p.iter().rev() {
            r = self.mul(r, x) ^ c;
        }
        r
    }
}

fn syndromes(gf: &Gf, block: &[u8], ecc: usize) -> Vec<u8> {
    (0..ecc)
        .map(|i| {
            let x = gf.pow_a(i);
            block.iter().fold(0u8, |acc, &b| gf.mul(acc, x) ^ b)
        })
        .collect()
}

/// Sửa lỗi tại chỗ. `block[0]` là hệ số bậc cao nhất. `false` nếu quá nhiều lỗi.
fn rs_correct(gf: &Gf, block: &mut [u8], ecc: usize) -> bool {
    let s = syndromes(gf, block, ecc);
    if s.iter().all(|&x| x == 0) {
        return true;
    }
    // Berlekamp–Massey → đa thức định vị lỗi Λ (hệ số bậc thấp trước).
    let mut lambda = vec![1u8];
    let mut prev = vec![1u8];
    let mut l = 0usize;
    let mut m = 1usize;
    let mut b = 1u8;
    for n in 0..ecc {
        let mut d = s[n];
        for i in 1..=l.min(lambda.len() - 1) {
            d ^= gf.mul(lambda[i], s[n - i]);
        }
        if d == 0 {
            m += 1;
            continue;
        }
        let coef = gf.div(d, b);
        let mut next = lambda.clone();
        if next.len() < prev.len() + m {
            next.resize(prev.len() + m, 0);
        }
        for (i, &p) in prev.iter().enumerate() {
            next[i + m] ^= gf.mul(coef, p);
        }
        if 2 * l <= n {
            l = n + 1 - l;
            prev = lambda;
            b = d;
            m = 1;
        } else {
            m += 1;
        }
        lambda = next;
    }
    while lambda.len() > 1 && *lambda.last().unwrap() == 0 {
        lambda.pop();
    }
    let errs = lambda.len() - 1;
    if errs == 0 || errs * 2 > ecc {
        return false;
    }
    // Ω(x) = S(x)·Λ(x) mod x^ecc.
    let mut omega = vec![0u8; ecc];
    for (i, &li) in lambda.iter().enumerate() {
        for (j, &sj) in s.iter().enumerate() {
            if i + j < ecc {
                omega[i + j] ^= gf.mul(li, sj);
            }
        }
    }
    // Λ'(x): đạo hàm hình thức (chỉ giữ hệ số bậc lẻ).
    let deriv: Vec<u8> = (1..lambda.len())
        .map(|i| if i % 2 == 1 { lambda[i] } else { 0 })
        .collect();
    let n = block.len();
    let mut found = 0;
    for j in 0..n {
        // Vị trí j (bậc j) ↔ X = α^j; nghiệm của Λ là X^-1.
        let x_inv = gf.pow_a(255 - (j % 255));
        if gf.eval_low(&lambda, x_inv) != 0 {
            continue;
        }
        let x = gf.pow_a(j);
        let num = gf.mul(x, gf.eval_low(&omega, x_inv));
        let den = gf.eval_low(&deriv, x_inv);
        if den == 0 {
            return false;
        }
        block[n - 1 - j] ^= gf.div(num, den);
        found += 1;
    }
    found == errs && syndromes(gf, block, ecc).iter().all(|&x| x == 0)
}

/// Tách khối xen kẽ, sửa lỗi, trả về dãy byte dữ liệu.
fn correct_and_extract(raw: &[u8], ver: usize, ecl: Ecl) -> Option<Vec<u8>> {
    let nb = NUM_BLOCKS[ecl as usize][ver] as usize;
    let ecc = ECC_PER_BLOCK[ecl as usize][ver] as usize;
    let total = raw.len();
    let short_len = total / nb;
    let num_short = nb - total % nb;
    let short_data = short_len - ecc;
    let mut blocks = vec![vec![0u8; short_len + 1]; nb];
    let mut k = 0;
    for i in 0..=short_len {
        for (j, blk) in blocks.iter_mut().enumerate() {
            if i == short_data && j < num_short {
                continue;
            }
            blk[i] = *raw.get(k)?;
            k += 1;
        }
    }
    let gf = Gf::new();
    let mut data = Vec::new();
    for (j, mut blk) in blocks.into_iter().enumerate() {
        if j < num_short {
            blk.remove(short_data);
        }
        if !rs_correct(&gf, &mut blk, ecc) {
            return None;
        }
        let dl = blk.len() - ecc;
        data.extend_from_slice(&blk[..dl]);
    }
    Some(data)
}

// ---------- Giải dữ liệu ----------

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn left(&self) -> usize {
        self.data.len() * 8 - self.pos
    }
    fn read(&mut self, n: usize) -> Option<u32> {
        if n > self.left() {
            return None;
        }
        let mut v = 0u32;
        for _ in 0..n {
            let bit = (self.data[self.pos >> 3] >> (7 - (self.pos & 7))) & 1;
            v = (v << 1) | bit as u32;
            self.pos += 1;
        }
        Some(v)
    }
}

const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

fn decode_payload(data: &[u8], ver: usize) -> Option<String> {
    let mut bits = Bits { data, pos: 0 };
    let tier = if ver <= 9 {
        0
    } else if ver <= 26 {
        1
    } else {
        2
    };
    let mut out: Vec<u8> = Vec::new();
    let mut any = false;
    while bits.left() >= 4 {
        let mode = bits.read(4)?;
        match mode {
            0 => break,
            1 => {
                let mut n = bits.read([10, 12, 14][tier])? as usize;
                while n >= 3 {
                    let v = bits.read(10)?;
                    out.extend(format!("{v:03}").bytes());
                    n -= 3;
                }
                if n == 2 {
                    out.extend(format!("{:02}", bits.read(7)?).bytes());
                } else if n == 1 {
                    out.extend(format!("{}", bits.read(4)?).bytes());
                }
            }
            2 => {
                let mut n = bits.read([9, 11, 13][tier])? as usize;
                while n >= 2 {
                    let v = bits.read(11)? as usize;
                    out.push(*ALNUM.get(v / 45)?);
                    out.push(*ALNUM.get(v % 45)?);
                    n -= 2;
                }
                if n == 1 {
                    out.push(*ALNUM.get(bits.read(6)? as usize)?);
                }
            }
            4 => {
                let n = bits.read([8, 16, 16][tier])?;
                for _ in 0..n {
                    out.push(bits.read(8)? as u8);
                }
            }
            7 => {
                // ECI: bỏ qua chỉ định bảng mã (đa số là UTF-8).
                let first = bits.read(8)?;
                if first & 0x80 != 0 {
                    bits.read(if first & 0x40 != 0 { 16 } else { 8 })?;
                }
            }
            _ => return None, // Kanji / FNC1 / structured append: chưa hỗ trợ
        }
        any = true;
    }
    if !any {
        return None;
    }
    Some(match String::from_utf8(out) {
        Ok(s) => s,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(), // Latin-1
    })
}

/// Giải mã một ma trận module đã lấy mẫu.
fn decode_grid(g: &Grid) -> Option<String> {
    let ver = (g.size.checked_sub(17)?) / 4;
    if !(1..=40).contains(&ver) || ver * 4 + 17 != g.size {
        return None;
    }
    if ver >= 7 && !version_matches(g, ver) {
        return None;
    }
    let (ecl, mask) = decode_format(&read_format_words(g))?;
    let raw = read_codewords(g, ver, mask);
    let data = correct_and_extract(&raw, ver, ecl)?;
    decode_payload(&data, ver)
}

// ---------- Tìm mã QR trong ảnh ----------

/// Ảnh nhị phân: `true` = điểm tối.
struct Binary {
    w: usize,
    h: usize,
    px: Vec<bool>,
}

impl Binary {
    fn at(&self, x: i64, y: i64) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && self.px[y as usize * self.w + x as usize]
    }
}

/// Ngưỡng Otsu trên histogram độ sáng.
fn otsu(lum: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &v in lum {
        hist[v as usize] += 1;
    }
    let total = lum.len() as f64;
    let sum_all: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let (mut w_b, mut sum_b, mut best, mut best_t) = (0f64, 0f64, -1f64, 128u8);
    for (t, &c) in hist.iter().enumerate() {
        w_b += c as f64;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += t as f64 * c as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            best_t = t as u8;
        }
    }
    best_t
}

#[derive(Clone, Copy, Debug)]
struct Finder {
    x: f32,
    y: f32,
    module: f32,
    count: u32,
}

/// 5 đoạn liên tiếp có tỉ lệ 1:1:3:1:1 không.
fn ratio_ok(r: &[usize; 5]) -> bool {
    let total: usize = r.iter().sum();
    if total < 7 {
        return false;
    }
    let m = total as f32 / 7.0;
    let tol = m * 0.6;
    (r[0] as f32 - m).abs() < tol
        && (r[1] as f32 - m).abs() < tol
        && (r[2] as f32 - 3.0 * m).abs() < 3.0 * tol
        && (r[3] as f32 - m).abs() < tol
        && (r[4] as f32 - m).abs() < tol
}

/// Đo 5 đoạn quanh (cx, cy) theo hướng (dx, dy) → (tâm theo trục đó, tổng độ dài).
fn cross_check(b: &Binary, cx: i64, cy: i64, dx: i64, dy: i64, max: usize) -> Option<(f32, usize)> {
    if !b.at(cx, cy) {
        return None;
    }
    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < b.w && (y as usize) < b.h;
    let mut r = [0usize; 5];
    // Lùi: tâm (tối) → trắng → tối.
    let (mut x, mut y) = (cx, cy);
    for (idx, want) in [(2usize, true), (1, false), (0, true)] {
        while inside(x, y) && b.at(x, y) == want {
            r[idx] += 1;
            if r[idx] > max {
                return None;
            }
            x -= dx;
            y -= dy;
        }
    }
    // Tiến: phần còn lại của tâm → trắng → tối.
    let (mut x, mut y) = (cx + dx, cy + dy);
    for (idx, want) in [(2usize, true), (3, false), (4, true)] {
        while inside(x, y) && b.at(x, y) == want {
            r[idx] += 1;
            if r[idx] > max {
                return None;
            }
            x += dx;
            y += dy;
        }
    }
    if r.contains(&0) || !ratio_ok(&r) {
        return None;
    }
    // `end` = điểm đầu tiên sau đoạn 4 → tâm = end - r4 - r3 - r2/2.
    let end = if dx != 0 { x } else { y } as f32;
    let center = end - r[4] as f32 - r[3] as f32 - r[2] as f32 / 2.0;
    Some((center, r.iter().sum()))
}

fn find_finders(b: &Binary) -> Vec<Finder> {
    let mut found: Vec<Finder> = Vec::new();
    for y in 0..b.h {
        let row = &b.px[y * b.w..(y + 1) * b.w];
        // Run-length của hàng.
        let mut runs: Vec<(usize, usize, bool)> = Vec::new();
        let mut start = 0;
        for x in 1..=b.w {
            if x == b.w || row[x] != row[start] {
                runs.push((start, x - start, row[start]));
                start = x;
            }
        }
        for i in 0..runs.len().saturating_sub(4) {
            if !runs[i].2 {
                continue;
            }
            let r = [
                runs[i].1,
                runs[i + 1].1,
                runs[i + 2].1,
                runs[i + 3].1,
                runs[i + 4].1,
            ];
            if !ratio_ok(&r) {
                continue;
            }
            let total: usize = r.iter().sum();
            let cx = runs[i + 2].0 as f32 + runs[i + 2].1 as f32 / 2.0;
            let Some((cy, vt)) = cross_check(b, cx as i64, y as i64, 0, 1, total) else {
                continue;
            };
            let Some((cx2, ht)) = cross_check(b, cx as i64, cy as i64, 1, 0, total) else {
                continue;
            };
            let module = (vt + ht) as f32 / 14.0;
            if let Some(f) = found
                .iter_mut()
                .find(|f| (f.x - cx2).abs() <= module && (f.y - cy).abs() <= module)
            {
                let n = f.count as f32;
                f.x = (f.x * n + cx2) / (n + 1.0);
                f.y = (f.y * n + cy) / (n + 1.0);
                f.module = (f.module * n + module) / (n + 1.0);
                f.count += 1;
            } else {
                found.push(Finder {
                    x: cx2,
                    y: cy,
                    module,
                    count: 1,
                });
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.count));
    found.truncate(12);
    found
}

fn dist(a: &Finder, b: &Finder) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// Bộ 3 finder (TL, TR, BL) hợp lệ, xếp theo độ "vuông" tốt nhất.
fn triples(f: &[Finder]) -> Vec<(Finder, Finder, Finder)> {
    let mut out: Vec<(f32, Finder, Finder, Finder)> = Vec::new();
    for i in 0..f.len() {
        for j in i + 1..f.len() {
            for k in j + 1..f.len() {
                let p = [f[i], f[j], f[k]];
                let ms = [p[0].module, p[1].module, p[2].module];
                let (mn, mx) = (
                    ms.iter().cloned().fold(f32::MAX, f32::min),
                    ms.iter().cloned().fold(0.0, f32::max),
                );
                if mx > mn * 1.5 {
                    continue;
                }
                // Đỉnh góc vuông = đỉnh đối diện cạnh dài nhất.
                let d = [dist(&p[1], &p[2]), dist(&p[0], &p[2]), dist(&p[0], &p[1])];
                let tl = (0..3)
                    .max_by(|&a, &b| d[a].partial_cmp(&d[b]).unwrap())
                    .unwrap();
                let (a, b) = ((tl + 1) % 3, (tl + 2) % 3);
                let (la, lb) = (dist(&p[tl], &p[a]), dist(&p[tl], &p[b]));
                let hyp = d[tl];
                let leg_err = (la - lb).abs() / la.max(lb);
                let hyp_err = (hyp - (la * la + lb * lb).sqrt()).abs() / hyp;
                let m = (ms[0] + ms[1] + ms[2]) / 3.0;
                if leg_err > 0.2 || hyp_err > 0.1 || la.min(lb) < 10.0 * m {
                    continue;
                }
                let (t, mut ra, mut rb) = (p[tl], p[a], p[b]);
                let cross = (ra.x - t.x) * (rb.y - t.y) - (ra.y - t.y) * (rb.x - t.x);
                if cross < 0.0 {
                    std::mem::swap(&mut ra, &mut rb);
                }
                out.push((leg_err + hyp_err, t, ra, rb));
            }
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    out.into_iter().map(|(_, a, b, c)| (a, b, c)).collect()
}

fn sample(b: &Binary, tl: &Finder, tr: &Finder, bl: &Finder, size: usize) -> Grid {
    let span = (size - 7) as f32;
    let ex = ((tr.x - tl.x) / span, (tr.y - tl.y) / span);
    let ey = ((bl.x - tl.x) / span, (bl.y - tl.y) / span);
    let mut dark = vec![false; size * size];
    for r in 0..size {
        for c in 0..size {
            let (u, v) = (c as f32 - 3.0, r as f32 - 3.0);
            let px = tl.x + u * ex.0 + v * ey.0;
            let py = tl.y + u * ex.1 + v * ey.1;
            dark[r * size + c] = b.at(px.floor() as i64, py.floor() as i64);
        }
    }
    Grid { size, dark }
}

fn decode_binary(b: &Binary) -> Option<String> {
    let finders = find_finders(b);
    for (tl, tr, bl) in triples(&finders).into_iter().take(6) {
        let m = (tl.module + tr.module + bl.module) / 3.0;
        let modules = (dist(&tl, &tr) + dist(&tl, &bl)) / 2.0 / m + 7.0;
        let ver_est = ((modules - 17.0) / 4.0).round() as i32;
        for dv in [0, 1, -1, 2, -2] {
            let ver = ver_est + dv;
            if !(1..=40).contains(&ver) {
                continue;
            }
            let g = sample(b, &tl, &tr, &bl, ver as usize * 4 + 17);
            if let Some(s) = decode_grid(&g) {
                return Some(s);
            }
        }
    }
    None
}

/// Tìm & giải mã QR trong ảnh BGRA 8-bit (top-down). Thử cả ảnh đảo màu (QR sáng trên nền tối).
pub fn decode_bgra(w: usize, h: usize, bgra: &[u8]) -> Option<String> {
    if w < 21 || h < 21 || bgra.len() < w * h * 4 {
        return None;
    }
    let lum: Vec<u8> = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .take(w * h)
        .map(|p| ((p[2] as u32 * 77 + p[1] as u32 * 150 + p[0] as u32 * 29) >> 8) as u8)
        .collect();
    let t = otsu(&lum);
    let mut bin = Binary {
        w,
        h,
        px: lum.iter().map(|&v| v <= t).collect(),
    };
    if let Some(s) = decode_binary(&bin) {
        return Some(s);
    }
    for p in bin.px.iter_mut() {
        *p = !*p;
    }
    decode_binary(&bin)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        text: String,
        rows: Vec<Vec<bool>>,
    }

    fn fixtures() -> Vec<Fixture> {
        let src = include_str!("../testdata/qr_fixtures.txt");
        let mut out = Vec::new();
        let mut cur: Option<Fixture> = None;
        for line in src.lines() {
            if let Some(t) = line.strip_prefix("= ") {
                if let Some(f) = cur.take() {
                    out.push(f);
                }
                cur = Some(Fixture {
                    text: t.to_string(),
                    rows: Vec::new(),
                });
            } else if line.starts_with('#') || line.is_empty() {
                continue;
            } else if let Some(f) = cur.as_mut() {
                f.rows.push(line.bytes().map(|b| b == b'1').collect());
            }
        }
        out.extend(cur);
        out
    }

    fn grid(f: &Fixture) -> Grid {
        Grid {
            size: f.rows.len(),
            dark: f.rows.concat(),
        }
    }

    /// Vẽ ma trận thành ảnh BGRA: mỗi module `scale` px, viền trắng 4 module, lệch (ox, oy).
    fn render(f: &Fixture, scale: f32, ox: usize, oy: usize) -> (usize, usize, Vec<u8>) {
        let n = f.rows.len();
        let side = ((n + 8) as f32 * scale).ceil() as usize;
        let (w, h) = (side + ox + 7, side + oy + 3);
        let mut px = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let mx = ((x as f32 - ox as f32) / scale).floor() as i64 - 4;
                let my = ((y as f32 - oy as f32) / scale).floor() as i64 - 4;
                if mx >= 0
                    && my >= 0
                    && (mx as usize) < n
                    && (my as usize) < n
                    && f.rows[my as usize][mx as usize]
                {
                    let i = (y * w + x) * 4;
                    px[i..i + 3].copy_from_slice(&[20, 24, 30]);
                }
            }
        }
        (w, h, px)
    }

    #[test]
    fn tables_consistent() {
        // Mọi version/mức: tổng codeword chia đều được thành khối, data > 0.
        for ver in 1..=40 {
            let raw = num_raw_data_modules(ver) / 8;
            for e in 0..4 {
                let nb = NUM_BLOCKS[e][ver] as usize;
                let ecc = ECC_PER_BLOCK[e][ver] as usize;
                assert!(raw / nb > ecc, "v{ver} e{e}");
            }
        }
        assert_eq!(num_raw_data_modules(1), 208);
        assert_eq!(alignment_positions(7), vec![6, 22, 38]);
        assert_eq!(alignment_positions(32), vec![6, 34, 60, 86, 112, 138]);
        assert_eq!(version_word(7), 0x07C94);
    }

    #[test]
    fn decodes_all_fixture_matrices() {
        let fx = fixtures();
        assert!(fx.len() >= 7);
        for f in &fx {
            assert_eq!(decode_grid(&grid(f)).as_deref(), Some(f.text.as_str()));
        }
    }

    #[test]
    fn corrects_flipped_modules() {
        for f in fixtures() {
            let mut g = grid(&f);
            let n = g.size;
            let func = function_map((n - 17) / 4);
            // Lật vài module dữ liệu ở các vùng khác nhau.
            let mut flipped = 0;
            let mut i = n * 9 + 9;
            while flipped < 3 && i < n * n {
                if !func[i] {
                    g.dark[i] = !g.dark[i];
                    flipped += 1;
                }
                i += n * 3 + 5;
            }
            assert_eq!(decode_grid(&g).as_deref(), Some(f.text.as_str()));
        }
    }

    #[test]
    fn decodes_rendered_images() {
        for (i, f) in fixtures().iter().enumerate() {
            for (scale, ox, oy) in [(4.0, 3, 5), (3.0, 11, 0), (2.5, 0, 7)] {
                let (w, h, px) = render(f, scale, ox, oy);
                assert_eq!(
                    decode_bgra(w, h, &px).as_deref(),
                    Some(f.text.as_str()),
                    "fixture {i} scale {scale}"
                );
            }
        }
    }

    #[test]
    fn decodes_inverted_and_ignores_noise() {
        let f = &fixtures()[2];
        let (w, h, mut px) = render(f, 4.0, 2, 2);
        for p in px.iter_mut() {
            *p = 255 - *p;
        }
        assert_eq!(decode_bgra(w, h, &px).as_deref(), Some(f.text.as_str()));
        // Ảnh trơn không có QR.
        assert_eq!(decode_bgra(100, 80, &vec![200u8; 100 * 80 * 4]), None);
    }
}
