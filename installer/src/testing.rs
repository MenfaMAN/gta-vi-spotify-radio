//! Folders and sample files for the tests. Every test gets a folder of its own and clears it.

use crate::{
    install::Stamp,
    names::{INSTALL_TXT, PLUGIN},
    payload::Payload,
};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

static COUNT: AtomicU32 = AtomicU32::new(0);

pub struct Folder {
    root: PathBuf,
}

impl Folder {
    /// An empty folder under SETUP_TEST_DIR, or under the PC's temporary folder.
    pub fn new(name: &str) -> Folder {
        let base = env::var_os("SETUP_TEST_DIR").map(PathBuf::from).unwrap_or_else(env::temp_dir);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let root = base.join(format!("setup-test-{}-{number}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a test folder can be made");
        Folder { root }
    }

    /// A folder that looks like a game folder: it has an engine.
    pub fn game(name: &str) -> Folder {
        let folder = Folder::new(name);
        folder.put("vodka.exe", b"not a real game");
        folder.put("data/7952987A/saves/v26/save.bin", b"a save that must never change");
        folder
    }

    /// A folder with one runner in it, laid out as its download is.
    pub fn layout(name: &str, layout: &Layout) -> Folder {
        let folder = Folder::new(name);
        for (file, text) in layout.files {
            folder.put(file, text.as_bytes());
        }
        for near in layout.near {
            folder.put(&format!("{near}/something.txt"), b"theirs");
        }
        folder
    }

    /// A game folder that has the loader too, with settings of the person's own.
    pub fn with_loader(name: &str) -> Folder {
        let folder = Folder::game(name);
        folder.put("xinput1_4.dll", b"their loader");
        folder.put("vise_core.dll", b"their core");
        folder.put("vise.ini", b"[vise]\r\ntick_hz = 30\r\nenable_overlay = true\r\n\r\n[dev_bridge]\r\nenabled = false\r\n");
        folder
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.path(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("a test folder can be made");
        }
        fs::write(path, bytes).expect("a test file can be written");
    }

    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.path(name)).ok()
    }

    pub fn text(&self, name: &str) -> String {
        String::from_utf8_lossy(&self.get(name).unwrap_or_default()).to_string()
    }

    pub fn has(&self, name: &str) -> bool {
        self.path(name).exists()
    }

    /// Every file and every empty folder below the root, with the files' bytes.
    pub fn snapshot(&self) -> BTreeMap<String, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        walk(&self.root, &self.root, &mut found);
        found
    }
}

fn walk(root: &Path, folder: &Path, found: &mut BTreeMap<String, Option<Vec<u8>>>) {
    let entries: Vec<PathBuf> = fs::read_dir(folder).map(|list| list.flatten().map(|entry| entry.path()).collect()).unwrap_or_default();
    let name = |path: &Path| path.strip_prefix(root).unwrap_or(path).display().to_string().replace('\\', "/");
    if entries.is_empty() && folder != root {
        found.insert(name(folder) + "/", None);
    }
    for path in entries {
        if path.is_dir() {
            walk(root, &path, found);
        } else {
            found.insert(name(&path), fs::read(&path).ok());
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub const TEXTS: [&str; 3] = ["plugins/spotify_radio/LICENSE.txt", "plugins/spotify_radio/DISCLAIMER.txt", INSTALL_TXT];

/// The files of a made-up version of the mod.
pub fn files(version: &str) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (PLUGIN, format!("the plugin, version {version}").into_bytes()),
        (TEXTS[0], b"the licence".to_vec()),
        (TEXTS[1], b"# Disclaimer\n\nRead this.\n".to_vec()),
        (TEXTS[2], format!("AuxVI {version}\r\nhttps://example.invalid\r\n").into_bytes()),
    ]
}

/// Runs `with` on a payload of that made-up version.
pub fn with_payload<R>(version: &str, with: impl FnOnce(&Payload) -> R) -> R {
    let owned = files(version);
    let borrowed: Vec<(&str, &[u8])> = owned.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();
    with(&Payload { version, files: &borrowed })
}

pub fn stamp(second: u16) -> Stamp {
    Stamp::of(2026, 12, 23, 14, 15, second)
}

/// How a runner's folders look on the disk, with made-up files.
pub struct Layout {
    /// What it is called in the window.
    pub name: &'static str,
    /// The folder the download makes.
    pub root: &'static str,
    /// The folder with the engine.
    pub engine: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    /// Other folders somebody may show.
    pub near: &'static [&'static str],
}

pub const LAYOUTS: [Layout; 7] = [
    Layout {
        name: "VODKA",
        root: "VODKA",
        engine: "VODKA/app",
        files: &[("VODKA/app/vodka.exe", "engine"), ("VODKA/app/vodka-launcher.exe", "launcher")],
        near: &["VODKA/app/data"],
    },
    Layout {
        name: "LarpCity",
        root: "Larp",
        engine: "Larp/bin",
        files: &[("Larp/bin/larp.exe", "engine"), ("Larp/bin/launch.ps1", "script"), ("Larp/series-x.cmd", "script"), ("Larp/BUILD.txt", "LarpCity v1.3.1 - Windows NVIDIA (FULL)\r\n")],
        near: &["Larp/data", "Larp/bin/shader-replace"],
    },
    Layout {
        name: "larp-more-better",
        root: "LarpMoreBetter-0.8.1",
        engine: "LarpMoreBetter-0.8.1/bin",
        files: &[
            ("LarpMoreBetter-0.8.1/larp-launcher.exe", "launcher"),
            ("LarpMoreBetter-0.8.1/bin/larp.exe", "engine"),
            ("LarpMoreBetter-0.8.1/bin/larp-znver5.exe", "engine"),
            ("LarpMoreBetter-0.8.1/bin/BUILD.txt", "LarpMoreBetter 0.8.1 for Windows x64\r\nversion=0.8.1\r\n"),
        ],
        near: &["LarpMoreBetter-0.8.1/logs"],
    },
    Layout { name: "A larp build", root: "some-larp", engine: "some-larp/bin", files: &[("some-larp/bin/larp.exe", "engine"), ("some-larp/start.cmd", "script")], near: &["some-larp/data"] },
    Layout { name: "Clancy", root: "clancy", engine: "clancy/bin", files: &[("clancy/Clancy Launcher.exe", "launcher"), ("clancy/bin/clancy.exe", "engine")], near: &["clancy/data"] },
    Layout { name: "Tequila", root: "tequila", engine: "tequila", files: &[("tequila/tequila-launcher.exe", "launcher"), ("tequila/tequila.exe", "engine")], near: &["tequila/logs"] },
    Layout {
        name: "victory-bogdy",
        root: "VIctoryBogdy",
        engine: "VIctoryBogdy/launcher/versions/v2.5.0",
        files: &[
            ("VIctoryBogdy/launcher/config.json", "{\"selected\": \"v2.5.0\"}"),
            ("VIctoryBogdy/launcher/versions/v2.5.0/victory-amd.exe", "engine"),
            ("VIctoryBogdy/launcher/versions/v2.5.0/ViceHook.dll", "their hook"),
            ("VIctoryBogdy/launcher/versions/v2.5.0/mods/ViceHook.dll", "their hook"),
        ],
        near: &["VIctoryBogdy/launcher", "VIctoryBogdy/launcher/versions", "VIctoryBogdy/launcher/versions/v2.5.0/scripts"],
    },
];
