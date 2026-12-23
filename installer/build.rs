//! Puts the mod's files inside the program at build time.
//!
//! `RADIO_PAYLOAD` names a folder laid out like the download zip (`plugins/spotify_radio.asi` and
//! the three text files in `plugins/spotify_radio/`). Without it the program still builds, and says
//! that it has no plugin inside instead of installing.

use std::{env, fs, path::Path, path::PathBuf};

const FILES: [&str; 4] = [
    "plugins/spotify_radio.asi",
    "plugins/spotify_radio/LICENSE.txt",
    "plugins/spotify_radio/DISCLAIMER.txt",
    "plugins/spotify_radio/INSTALL.txt",
];

fn main() {
    println!("cargo:rerun-if-env-changed=RADIO_PAYLOAD");
    println!("cargo:rerun-if-env-changed=RADIO_VERSION");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=setup.manifest");
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo names the build folder"));
    let code = match env::var("RADIO_PAYLOAD") {
        Ok(folder) if !folder.trim().is_empty() => with_payload(Path::new(folder.trim())),
        _ => "pub const VERSION: &str = \"\";\npub const FILES: &[(&str, &[u8])] = &[];\n".to_string(),
    };
    fs::write(out.join("payload.rs"), code).expect("the build folder can be written to");
    embed_manifest();
}

/// The source lines that carry the files of the payload folder and the mod's version.
fn with_payload(folder: &Path) -> String {
    let folder = std::path::absolute(folder).expect("RADIO_PAYLOAD is a path");
    let mut code = format!("pub const VERSION: &str = {:?};\n", version(&folder));
    code.push_str("pub const FILES: &[(&str, &[u8])] = &[\n");
    for name in FILES {
        let file = folder.join(name);
        if !file.is_file() {
            panic!("RADIO_PAYLOAD: {} is missing. The folder must look like the unpacked download zip.", file.display());
        }
        println!("cargo:rerun-if-changed={}", file.display());
        let path = file.display().to_string().replace('\\', "/");
        code.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }
    code.push_str("];\n");
    code
}

/// The mod's version: `RADIO_VERSION`, else the first line of the payload's INSTALL.txt.
fn version(folder: &Path) -> String {
    if let Ok(version) = env::var("RADIO_VERSION") {
        if !version.trim().is_empty() {
            return version.trim().to_string();
        }
    }
    let text = fs::read_to_string(folder.join("plugins/spotify_radio/INSTALL.txt")).unwrap_or_default();
    let first = text.lines().next().unwrap_or_default();
    match first.trim().rsplit(' ').next() {
        Some(word) if word.chars().next().is_some_and(|c| c.is_ascii_digit()) => word.to_string(),
        _ => panic!("RADIO_PAYLOAD: INSTALL.txt does not start with the mod's version. Set RADIO_VERSION."),
    }
}

/// Windows reads from this that the program needs no admin rights and scales with each monitor.
fn embed_manifest() {
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo names the crate's folder"));
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", here.join("setup.manifest").display());
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
}
