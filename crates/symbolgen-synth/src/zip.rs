//! Minimal deterministic ZIP writer using the STORE method (no compression).
//!
//! Dataset archives contain PNG images (already compressed) and a small JSON
//! annotation file, so storing entries uncompressed keeps the writer tiny and
//! makes the archive readable by every reader, including the minimal streaming
//! ZIP readers used by the scanner benchmark pages. No ZIP64, no data
//! descriptors, ASCII/UTF-8 names only.

/// One entry of a STORE archive.
#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Builds a STORE-only ZIP archive. Timestamps are fixed (2020-01-01 00:00) so
/// identical inputs produce identical archives.
pub fn build_zip(entries: &[ZipEntry]) -> Result<Vec<u8>, String> {
    if entries.len() > 65_535 {
        return Err("too many ZIP entries".into());
    }
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<(u32, u32, u32, u32, String)> = Vec::with_capacity(entries.len());
    let dos_time: u16 = 0;
    let dos_date: u16 = ((2020 - 1980) << 9) | (1 << 5) | 1;
    const FLAGS: u16 = 0x0800; // UTF-8 file names

    for entry in entries {
        let name = entry.name.as_bytes();
        if name.is_empty() || name.len() > 65_535 {
            return Err("invalid ZIP entry name".into());
        }
        let offset = out.len() as u32;
        let crc = crc32(&entry.data);
        let size = entry.data.len() as u32;
        push_u32(&mut out, 0x0403_4b50);
        push_u16(&mut out, 20); // version needed
        push_u16(&mut out, FLAGS);
        push_u16(&mut out, 0); // method: store
        push_u16(&mut out, dos_time);
        push_u16(&mut out, dos_date);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, name.len() as u16);
        push_u16(&mut out, 0); // extra length
        out.extend_from_slice(name);
        out.extend_from_slice(&entry.data);
        central.push((crc, size, offset, name.len() as u32, entry.name.clone()));
    }

    let central_start = out.len() as u32;
    for (crc, size, offset, name_len, name) in &central {
        let name_bytes = name.as_bytes();
        push_u32(&mut out, 0x0201_4b50);
        push_u16(&mut out, 20); // version made by
        push_u16(&mut out, 20); // version needed
        push_u16(&mut out, FLAGS);
        push_u16(&mut out, 0);
        push_u16(&mut out, dos_time);
        push_u16(&mut out, dos_date);
        push_u32(&mut out, *crc);
        push_u32(&mut out, *size);
        push_u32(&mut out, *size);
        push_u16(&mut out, *name_len as u16);
        push_u16(&mut out, 0); // extra
        push_u16(&mut out, 0); // comment
        push_u16(&mut out, 0); // disk number
        push_u16(&mut out, 0); // internal attrs
        push_u32(&mut out, 0); // external attrs
        push_u32(&mut out, *offset);
        out.extend_from_slice(name_bytes);
    }
    let central_size = out.len() as u32 - central_start;

    push_u32(&mut out, 0x0605_4b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries.len() as u16);
    push_u16(&mut out, entries.len() as u16);
    push_u32(&mut out, central_size);
    push_u32(&mut out, central_start);
    push_u16(&mut out, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn zip_has_store_entries_and_eocd() {
        let zip = build_zip(&[
            ZipEntry {
                name: "annotations.json".into(),
                data: b"{\"format\":\"barcode-benchmark/1.0\"}".to_vec(),
            },
            ZipEntry {
                name: "sample.png".into(),
                data: vec![0x89, b'P', b'N', b'G', 1, 2, 3],
            },
        ])
        .unwrap();
        assert_eq!(&zip[0..4], b"PK\x03\x04");
        let eocd = zip.len() - 22;
        assert_eq!(&zip[eocd..eocd + 4], b"PK\x05\x06");
        let entries = u16::from_le_bytes([zip[eocd + 10], zip[eocd + 11]]);
        assert_eq!(entries, 2);
    }
}
