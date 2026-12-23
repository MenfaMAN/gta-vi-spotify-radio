//! Reads single files out of a zip archive held in memory. Enough for the loader's bundle.

use miniz_oxide::inflate::decompress_to_vec_with_limit;

struct Item {
    name: String,
    method: u16,
    crc: u32,
    packed: usize,
    size: usize,
    header: usize,
}

pub struct Archive<'a> {
    data: &'a [u8],
    items: Vec<Item>,
}

const BROKEN: &str = "The archive is damaged.";

impl<'a> Archive<'a> {
    /// Reads the archive's list of files, which sits at its end.
    pub fn open(data: &'a [u8]) -> Result<Archive<'a>, String> {
        let last = data.len().checked_sub(22).ok_or(BROKEN)?;
        let end = (0..=last).rev().take(70_000).find(|&at| data[at..].starts_with(b"PK\x05\x06")).ok_or(BROKEN)?;
        let count = u16_at(data, end + 10)? as usize;
        let mut at = u32_at(data, end + 16)? as usize;
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            if u32_at(data, at)? != 0x0201_4b50 {
                return Err(BROKEN.into());
            }
            let name_len = u16_at(data, at + 28)? as usize;
            let skip = u16_at(data, at + 30)? as usize + u16_at(data, at + 32)? as usize;
            let name = data.get(at + 46..at + 46 + name_len).ok_or(BROKEN)?;
            items.push(Item {
                name: String::from_utf8_lossy(name).replace('\\', "/"),
                method: u16_at(data, at + 10)?,
                crc: u32_at(data, at + 16)?,
                packed: u32_at(data, at + 20)? as usize,
                size: u32_at(data, at + 24)? as usize,
                header: u32_at(data, at + 42)? as usize,
            });
            at += 46 + name_len + skip;
        }
        Ok(Archive { data, items })
    }

    #[cfg(test)]
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|item| item.name.as_str())
    }

    /// The bytes of one file, unpacked and checked against the archive's own checksum.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let item = self.items.iter().find(|item| item.name == name).ok_or_else(|| format!("The archive has no {name}."))?;
        let data = self.data;
        if u32_at(data, item.header)? != 0x0403_4b50 {
            return Err(BROKEN.into());
        }
        let start = item.header + 30 + u16_at(data, item.header + 26)? as usize + u16_at(data, item.header + 28)? as usize;
        let packed = data.get(start..start + item.packed).ok_or(BROKEN)?;
        let bytes = match item.method {
            0 => packed.to_vec(),
            8 => decompress_to_vec_with_limit(packed, item.size).map_err(|_| BROKEN.to_string())?,
            _ => return Err(format!("{name} is packed in a way this program cannot read.")),
        };
        if bytes.len() != item.size || crc32(&bytes) != item.crc {
            return Err(format!("{name} in the archive is damaged."));
        }
        Ok(bytes)
    }
}

fn u16_at(data: &[u8], at: usize) -> Result<u16, String> {
    let bytes = data.get(at..at + 2).ok_or(BROKEN)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Result<u32, String> {
    let bytes = data.get(at..at + 4).ok_or(BROKEN)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The checksum zip archives and PNG pictures use.
pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let mut value = index as u32;
        for _ in 0..8 {
            value = if value & 1 != 0 { 0xEDB8_8320 ^ (value >> 1) } else { value >> 1 };
        }
        *slot = value;
    }
    let mut crc = !0u32;
    for &byte in data {
        crc = table[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Makes a zip archive, for the tests.
#[cfg(test)]
pub fn pack(files: &[(&str, &[u8])], squeeze: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut list = Vec::new();
    for (name, bytes) in files {
        let packed = if squeeze { miniz_oxide::deflate::compress_to_vec(bytes, 6) } else { bytes.to_vec() };
        let method: u16 = if squeeze { 8 } else { 0 };
        let mut common = Vec::new();
        common.extend(20u16.to_le_bytes());
        common.extend(0u16.to_le_bytes());
        common.extend(method.to_le_bytes());
        common.extend(0u32.to_le_bytes());
        common.extend(crc32(bytes).to_le_bytes());
        common.extend((packed.len() as u32).to_le_bytes());
        common.extend((bytes.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());
        let header = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(&packed);
        list.extend(b"PK\x01\x02");
        list.extend(20u16.to_le_bytes());
        list.extend(&common);
        list.extend([0u8; 10]);
        list.extend(header.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&list);
    out.extend(b"PK\x05\x06");
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_of_a_known_text() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn reads_plain_and_squeezed_files() {
        let long: Vec<u8> = b"the same words again and again. ".repeat(500);
        for squeeze in [false, true] {
            let packed = pack(&[("a/one.txt", b"one"), ("a/long.txt", &long)], squeeze);
            let archive = Archive::open(&packed).expect("a good archive");
            assert_eq!(archive.names().collect::<Vec<_>>(), ["a/one.txt", "a/long.txt"]);
            assert_eq!(archive.read("a/one.txt").as_deref(), Ok(&b"one"[..]));
            assert_eq!(archive.read("a/long.txt"), Ok(long.clone()));
            assert!(archive.read("a/none.txt").is_err());
        }
    }

    #[test]
    fn a_damaged_file_is_not_given_out() {
        let mut packed = pack(&[("one.txt", b"some words in a file")], false);
        packed[40] ^= 0xFF;
        let archive = Archive::open(&packed).expect("the list is still good");
        assert!(archive.read("one.txt").is_err());
    }

    #[test]
    fn what_is_not_a_zip_is_refused() {
        assert!(Archive::open(b"").is_err());
        assert!(Archive::open(b"<html>Not found</html> and some more words").is_err());
        let packed = pack(&[("one.txt", b"words")], false);
        assert!(Archive::open(&packed[..packed.len() - 30]).is_err());
    }
}
