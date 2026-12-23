//! SHA-256 of bytes and of files.

use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The SHA-256 of the bytes, as 64 small hex letters.
pub fn sha256_hex(data: &[u8]) -> String {
    hex(Sha256::digest(data).as_slice())
}

/// The SHA-256 of a file, read piece by piece.
pub fn file_sha256(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(hasher.finalize().as_slice()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Remembers the hash of a file until its size or time changes, so that the window can look at
/// the game folder every second without reading megabytes each time.
#[derive(Default)]
pub struct HashCache {
    known: HashMap<PathBuf, (u64, Option<SystemTime>, String)>,
}

impl HashCache {
    /// The file's hash, or nothing when it cannot be read.
    pub fn of(&mut self, path: &Path) -> Option<String> {
        let meta = fs::metadata(path).ok()?;
        let key = (meta.len(), meta.modified().ok());
        if let Some((len, time, hash)) = self.known.get(path) {
            if (*len, *time) == key {
                return Some(hash.clone());
            }
        }
        let hash = file_sha256(path).ok()?;
        self.known.insert(path.to_path_buf(), (key.0, key.1, hash.clone()));
        Some(hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_known_text_gives_its_known_hash() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn a_file_hashes_like_its_bytes() {
        let folder = Folder::new("hash-file");
        let data: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
        folder.put("big.bin", &data);
        assert_eq!(file_sha256(&folder.path("big.bin")).ok(), Some(sha256_hex(&data)));
    }

    #[test]
    fn the_cache_notices_a_changed_file() {
        let folder = Folder::new("hash-cache");
        let mut cache = HashCache::default();
        folder.put("a.txt", b"one");
        assert_eq!(cache.of(&folder.path("a.txt")), Some(sha256_hex(b"one")));
        folder.put("a.txt", b"three");
        assert_eq!(cache.of(&folder.path("a.txt")), Some(sha256_hex(b"three")));
        assert_eq!(cache.of(&folder.path("missing.txt")), None);
    }
}
