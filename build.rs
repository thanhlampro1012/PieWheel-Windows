// Nhúng icon PieWheel vào exe (Explorer, Start Menu, Settings > Apps, taskbar dùng icon này).
// Không cần rc.exe / windres hay crate ngoài: tự ghi resource icon và phiên bản
// dạng COFF object có section `.rsrc` rồi đưa thẳng cho linker (link.exe và GNU ld đều nhận).

include!("src/icon_art.rs");

/// Màu accent mặc định (#539bf5) — giống icon khay khi chưa đổi theme.
const ACCENT: u32 = 0x539bf5;
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 96, 128];
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const LANG_EN_US: u16 = 0x0409;

/// Ảnh icon dạng DIB 32-bit: BITMAPINFOHEADER (cao ×2) + pixel BGRA hàng dưới trước + AND mask.
fn dib(size: u32) -> Vec<u8> {
    let px = pixels(size, ACCENT);
    let mask_row = size.div_ceil(32) * 4;
    let mut v = Vec::new();
    for x in [40u32, size, size * 2] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.extend_from_slice(&1u16.to_le_bytes()); // planes
    v.extend_from_slice(&32u16.to_le_bytes()); // bit count
    let image = size * size * 4 + mask_row * size;
    for x in [0u32, image, 0, 0, 0, 0] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    for y in (0..size).rev() {
        for x in 0..size {
            // 0xAARRGGBB little-endian = B G R A.
            v.extend_from_slice(&px[(y * size + x) as usize].to_le_bytes());
        }
    }
    for y in (0..size).rev() {
        let mut row = vec![0u8; mask_row as usize];
        for x in 0..size {
            if px[(y * size + x) as usize] >> 24 == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        v.extend_from_slice(&row);
    }
    v
}

// Các khối VERSIONINFO bắt đầu ở biên 4 byte. Độ dài giá trị chuỗi tính theo
// số đơn vị UTF-16 kể cả NUL, còn giá trị nhị phân tính theo byte.
fn version_block(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = vec![0, 0];
    let len = if text { value.len() / 2 } else { value.len() };
    data.extend_from_slice(&(len as u16).to_le_bytes());
    data.extend_from_slice(&u16::from(text).to_le_bytes());
    data.extend(wide_bytes(key));
    data.resize(data.len().next_multiple_of(4), 0);
    data.extend_from_slice(value);
    for child in children {
        data.resize(data.len().next_multiple_of(4), 0);
        data.extend_from_slice(child);
    }
    let size = u16::try_from(data.len()).expect("VERSIONINFO quá lớn");
    data[..2].copy_from_slice(&size.to_le_bytes());
    data
}

fn wide_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn version_info() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let major = env!("CARGO_PKG_VERSION_MAJOR").parse::<u16>().unwrap();
    let minor = env!("CARGO_PKG_VERSION_MINOR").parse::<u16>().unwrap();
    let patch = env!("CARGO_PKG_VERSION_PATCH").parse::<u16>().unwrap();
    let ms = (u32::from(major) << 16) | u32::from(minor);
    let ls = u32::from(patch) << 16;
    // VS_FIXEDFILEINFO: chữ ký, cấu trúc, hai cặp phiên bản, cờ, hệ điều hành,
    // loại ứng dụng, loại con và thời gian tạo.
    let fixed: Vec<u8> = [
        0xfeef04bd, 0x10000, ms, ls, ms, ls, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let strings = [
        ("FileVersion", version),
        ("ProductVersion", version),
        ("ProductName", "PieWheel"),
        ("FileDescription", "PieWheel"),
        ("OriginalFilename", "piewheel.exe"),
        ("LegalCopyright", "GPL-3.0-only"),
    ]
    .map(|(key, value)| version_block(key, true, &wide_bytes(value), &[]));
    // 0409 = en-US, 04B0 = Unicode (1200).
    let table = version_block("040904B0", true, &[], &strings);
    let info = version_block("StringFileInfo", true, &[], &[table]);
    let lang = [LANG_EN_US.to_le_bytes(), 1200u16.to_le_bytes()].concat();
    let translation = version_block("Translation", false, &lang, &[]);
    let var = version_block("VarFileInfo", true, &[], &[translation]);
    version_block("VS_VERSION_INFO", false, &fixed, &[info, var])
}

/// File COFF object chứa section `.rsrc` (cây thư mục resource Type → Name → Language).
/// Ghi object thay vì `.res` vì GNU ld không đọc `.res`; link.exe thì nhận cả hai.
fn coff(mut res: Vec<(u16, u16, Vec<u8>)>) -> Vec<u8> {
    res.sort_by_key(|r| (r.0, r.1));
    let mut types: Vec<u16> = res.iter().map(|r| r.0).collect();
    types.dedup();
    let dir = |n: usize| 16 + 8 * n;
    // Vị trí: gốc, thư mục từng type, thư mục language của từng resource, data entry, dữ liệu.
    let mut off = dir(types.len());
    let mut type_off = Vec::new();
    for &t in &types {
        type_off.push(off);
        off += dir(res.iter().filter(|r| r.0 == t).count());
    }
    let lang_off: Vec<usize> = (0..res.len()).map(|i| off + i * dir(1)).collect();
    off += res.len() * dir(1);
    let entry_off: Vec<usize> = (0..res.len()).map(|i| off + i * 16).collect();
    off += res.len() * 16;
    let mut data_off = Vec::new();
    for r in &res {
        off = off.next_multiple_of(8);
        data_off.push(off);
        off += r.2.len();
    }
    let size = off.next_multiple_of(4);

    let mut sec = vec![0u8; size];
    let put = |sec: &mut Vec<u8>, at: usize, b: &[u8]| sec[at..at + b.len()].copy_from_slice(b);
    let header =
        |sec: &mut Vec<u8>, at: usize, n: usize| put(sec, at + 14, &(n as u16).to_le_bytes());
    let link = |sec: &mut Vec<u8>, at: usize, id: u16, to: usize, is_dir: bool| {
        put(sec, at, &(id as u32).to_le_bytes());
        let v = to as u32 | if is_dir { 0x8000_0000 } else { 0 };
        put(sec, at + 4, &v.to_le_bytes());
    };
    header(&mut sec, 0, types.len());
    let mut relocs = Vec::new();
    for (ti, &t) in types.iter().enumerate() {
        link(&mut sec, 16 + 8 * ti, t, type_off[ti], true);
        let items: Vec<usize> = (0..res.len()).filter(|&i| res[i].0 == t).collect();
        header(&mut sec, type_off[ti], items.len());
        for (k, &i) in items.iter().enumerate() {
            let lang = lang_off[i];
            link(&mut sec, type_off[ti] + 16 + 8 * k, res[i].1, lang, true);
            header(&mut sec, lang, 1);
            link(&mut sec, lang + 16, LANG_EN_US, entry_off[i], false);
            // OffsetToData là RVA → linker sửa qua relocation ADDR32NB (giá trị đang ghi = offset trong section).
            put(&mut sec, entry_off[i], &(data_off[i] as u32).to_le_bytes());
            put(
                &mut sec,
                entry_off[i] + 4,
                &(res[i].2.len() as u32).to_le_bytes(),
            );
            put(&mut sec, data_off[i], &res[i].2);
            relocs.push(entry_off[i] as u32);
        }
    }

    let reloc_at = 20 + 40 + size;
    let sym_at = reloc_at + relocs.len() * 10;
    let mut o = Vec::new();
    o.extend_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    o.extend_from_slice(&1u16.to_le_bytes()); // 1 section
    for x in [0u32, sym_at as u32, 1] {
        o.extend_from_slice(&x.to_le_bytes());
    }
    o.extend_from_slice(&[0u8; 4]); // optional header size + characteristics
    o.extend_from_slice(b".rsrc\0\0\0");
    for x in [0u32, 0, size as u32, 60, reloc_at as u32, 0] {
        o.extend_from_slice(&x.to_le_bytes());
    }
    o.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // initialized data, read
    o.extend_from_slice(&sec);
    for r in relocs {
        o.extend_from_slice(&r.to_le_bytes());
        o.extend_from_slice(&0u32.to_le_bytes()); // symbol 0 = section .rsrc
        o.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }
    o.extend_from_slice(b".rsrc\0\0\0");
    o.extend_from_slice(&0u32.to_le_bytes()); // value
    o.extend_from_slice(&1i16.to_le_bytes()); // section 1
    o.extend_from_slice(&0u16.to_le_bytes()); // type
    o.extend_from_slice(&[3, 0]); // IMAGE_SYM_CLASS_STATIC, không aux
    o.extend_from_slice(&4u32.to_le_bytes()); // string table rỗng
    o
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon_art.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64")
    {
        return;
    }
    let mut res = Vec::new();
    let mut group = Vec::new();
    for w in [0u16, 1, SIZES.len() as u16] {
        group.extend_from_slice(&w.to_le_bytes());
    }
    for (i, &s) in SIZES.iter().enumerate() {
        let img = dib(s);
        let id = i as u16 + 1;
        group.extend_from_slice(&[(s % 256) as u8, (s % 256) as u8, 0, 0]);
        group.extend_from_slice(&1u16.to_le_bytes());
        group.extend_from_slice(&32u16.to_le_bytes());
        group.extend_from_slice(&(img.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
        res.push((RT_ICON, id, img));
    }
    // Nhóm icon id 1 = icon chính của exe (Explorer lấy nhóm đầu tiên).
    res.push((RT_GROUP_ICON, 1, group));
    res.push((RT_VERSION, 1, version_info()));

    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("piewheel_icon.obj");
    std::fs::write(&path, coff(res)).expect("ghi piewheel_icon.obj");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
