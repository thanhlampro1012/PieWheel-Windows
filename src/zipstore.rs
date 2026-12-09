//! Ghi file `.zip` tối giản (phương thức STORE — không nén) để gom nhiều file nộp bài.
//!
//! Không cần thư viện ngoài. File bài nộp (PDF, DOCX, ảnh) vốn đã nén sẵn nên STORE
//! gần như không thiệt dung lượng. Tên file trong zip dùng UTF-8 (cờ bit 11) → giữ được tiếng Việt.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static CRC_TABLE: [u32; 256] = crc_table();

/// CRC-32 (IEEE) tăng dần.
pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    for b in data {
        c = CRC_TABLE[((c ^ *b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

/// Ngày giờ dạng DOS dùng trong header zip.
#[derive(Clone, Copy, Debug)]
pub struct DosTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

impl DosTime {
    fn time(&self) -> u16 {
        (self.hour << 11) | (self.minute << 5) | (self.second / 2)
    }
    fn date(&self) -> u16 {
        ((self.year.saturating_sub(1980)) << 9) | (self.month << 5) | self.day
    }
}

struct Entry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
    is_dir: bool,
}

/// Liệt kê (đường dẫn thật, tên trong zip) — thư mục được duyệt đệ quy.
fn collect(
    path: &Path,
    prefix: &str,
    out: &mut Vec<(Option<PathBuf>, String)>,
) -> std::io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let zip_name = format!("{prefix}{name}");
    if path.is_dir() {
        out.push((None, format!("{zip_name}/")));
        let mut children: Vec<PathBuf> = std::fs::read_dir(path)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        children.sort();
        for c in children {
            collect(&c, &format!("{zip_name}/"), out)?;
        }
    } else {
        out.push((Some(path.to_path_buf()), zip_name));
    }
    Ok(())
}

fn too_big() -> std::io::Error {
    std::io::Error::other("File quá lớn cho zip thường (> 4 GB)")
}

/// Tạo `dest` chứa các `sources` (file hoặc thư mục).
pub fn write_zip(dest: &Path, sources: &[PathBuf], when: DosTime) -> std::io::Result<()> {
    let mut items = Vec::new();
    for s in sources {
        collect(s, "", &mut items)?;
    }
    let mut w = BufWriter::new(File::create(dest)?);
    let mut entries: Vec<Entry> = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];

    for (src, name) in items {
        let offset = u32::try_from(w.stream_position()?).map_err(|_| too_big())?;
        let name_bytes = name.as_bytes();
        // Header cục bộ; CRC & kích thước ghi tạm 0, vá lại sau khi chép dữ liệu.
        w.write_all(&0x0403_4b50u32.to_le_bytes())?;
        w.write_all(&20u16.to_le_bytes())?; // version needed
        w.write_all(&0x0800u16.to_le_bytes())?; // cờ UTF-8
        w.write_all(&0u16.to_le_bytes())?; // STORE
        w.write_all(&when.time().to_le_bytes())?;
        w.write_all(&when.date().to_le_bytes())?;
        let patch_pos = w.stream_position()?;
        w.write_all(&[0u8; 12])?; // crc, comp size, size
        w.write_all(&(name_bytes.len() as u16).to_le_bytes())?;
        w.write_all(&0u16.to_le_bytes())?; // extra len
        w.write_all(name_bytes)?;

        let (mut crc, mut size) = (0u32, 0u64);
        if let Some(path) = &src {
            let mut f = File::open(path)?;
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                crc = crc32_update(crc, &buf[..n]);
                size += n as u64;
                w.write_all(&buf[..n])?;
            }
        }
        let size = u32::try_from(size).map_err(|_| too_big())?;
        let end = w.stream_position()?;
        w.seek(SeekFrom::Start(patch_pos))?;
        w.write_all(&crc.to_le_bytes())?;
        w.write_all(&size.to_le_bytes())?;
        w.write_all(&size.to_le_bytes())?;
        w.seek(SeekFrom::Start(end))?;
        entries.push(Entry {
            name,
            crc,
            size,
            offset,
            is_dir: src.is_none(),
        });
    }

    let cd_start = w.stream_position()?;
    for e in &entries {
        let nb = e.name.as_bytes();
        w.write_all(&0x0201_4b50u32.to_le_bytes())?;
        w.write_all(&20u16.to_le_bytes())?; // made by
        w.write_all(&20u16.to_le_bytes())?; // needed
        w.write_all(&0x0800u16.to_le_bytes())?;
        w.write_all(&0u16.to_le_bytes())?;
        w.write_all(&when.time().to_le_bytes())?;
        w.write_all(&when.date().to_le_bytes())?;
        w.write_all(&e.crc.to_le_bytes())?;
        w.write_all(&e.size.to_le_bytes())?;
        w.write_all(&e.size.to_le_bytes())?;
        w.write_all(&(nb.len() as u16).to_le_bytes())?;
        w.write_all(&[0u8; 8])?; // extra, comment, disk, internal attr
        let ext_attr: u32 = if e.is_dir { 0x10 } else { 0x20 };
        w.write_all(&ext_attr.to_le_bytes())?;
        w.write_all(&e.offset.to_le_bytes())?;
        w.write_all(nb)?;
    }
    let cd_end = w.stream_position()?;
    let count = u16::try_from(entries.len()).map_err(|_| too_big())?;
    w.write_all(&0x0605_4b50u32.to_le_bytes())?;
    w.write_all(&[0u8; 4])?; // disk numbers
    w.write_all(&count.to_le_bytes())?;
    w.write_all(&count.to_le_bytes())?;
    w.write_all(&((cd_end - cd_start) as u32).to_le_bytes())?;
    w.write_all(&(cd_start as u32).to_le_bytes())?;
    w.write_all(&0u16.to_le_bytes())?;
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_known_value() {
        assert_eq!(crc32_update(0, b"hello"), 0x3610_a686);
        // Tăng dần cho kết quả giống tính 1 lần.
        assert_eq!(crc32_update(crc32_update(0, b"hel"), b"lo"), 0x3610_a686);
    }

    #[test]
    fn writes_valid_structure() {
        let dir = std::env::temp_dir().join(format!("pw_zip_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("bài 1.txt"), b"hello").unwrap();
        std::fs::write(dir.join("sub").join("b.txt"), b"world!").unwrap();
        let dest = dir.join("out.zip");
        let when = DosTime {
            year: 2026,
            month: 12,
            day: 9,
            hour: 8,
            minute: 51,
            second: 0,
        };
        write_zip(&dest, &[dir.join("bài 1.txt"), dir.join("sub")], when).unwrap();
        let bytes = std::fs::read(&dest).unwrap();
        assert_eq!(&bytes[..4], &[0x50, 0x4b, 0x03, 0x04]);
        // End of central directory: 3 mục (file, thư mục, file con).
        let eocd = bytes.len() - 22;
        assert_eq!(&bytes[eocd..eocd + 4], &[0x50, 0x4b, 0x05, 0x06]);
        assert_eq!(u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]), 3);
        // CRC của "hello" nằm ở header cục bộ đầu tiên (offset 14).
        assert_eq!(
            u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]),
            0x3610_a686
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
