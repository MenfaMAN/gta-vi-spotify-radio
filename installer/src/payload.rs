//! The mod's files as they were put inside this program when it was built (see build.rs).

use crate::{hash, names::PLUGIN};

mod built {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}

/// The files to install and the version they are.
#[derive(Clone, Copy)]
pub struct Payload<'a> {
    pub version: &'a str,
    /// Each file's place from the game folder, and its bytes.
    pub files: &'a [(&'a str, &'a [u8])],
}

impl Payload<'static> {
    /// What this program carries. Empty when it was built without the mod.
    pub fn embedded() -> Payload<'static> {
        Payload { version: built::VERSION, files: built::FILES }
    }
}

impl Payload<'_> {
    pub fn is_empty(&self) -> bool {
        self.file(PLUGIN).is_none()
    }

    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.iter().find(|(name, _)| *name == path).map(|(_, bytes)| *bytes)
    }

    /// The SHA-256 of the plugin file inside.
    pub fn plugin_hash(&self) -> Option<String> {
        self.file(PLUGIN).map(hash::sha256_hex)
    }
}
