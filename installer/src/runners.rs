//! The programs that start the game: how each is known on the disk, and where its folder is when
//! a folder near it was shown.
//!
//! What counts is the folder that has the ENGINE, the program the game runs in. The loader and
//! the `plugins` folder go beside it, not beside the launcher. Everything here only reads.

use serde_json::Value;
use std::{
    collections::VecDeque,
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Which program it is. Only those the mod was seen working on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Vodka,
    LarpCity,
    LarpMoreBetter,
    /// Has a larp.exe, and nothing beside it says whose.
    Larp,
    Clancy,
    Tequila,
    VictoryBogdy,
}

/// The engines' file names. larp.exe is shared: `kind_of_larp` tells whose it is.
const ENGINES: [(&str, Kind); 6] = [
    ("vodka.exe", Kind::Vodka),
    ("larp.exe", Kind::Larp),
    ("larp-znver5.exe", Kind::Larp),
    ("clancy.exe", Kind::Clancy),
    ("tequila.exe", Kind::Tequila),
    ("victory-amd.exe", Kind::VictoryBogdy),
];

/// Programs and scripts that start an engine: they stand beside it or one folder above it.
pub const LAUNCHERS: [&str; 7] =
    ["vodka-launcher.exe", "larp-launcher.exe", "clancy launcher.exe", "clancy.cmd", "tequila-launcher.exe", "series-x.cmd", "series-s.cmd"];

/// This launcher keeps its engines in a folder of the user's profile, wherever it lies itself.
pub const BOGDY_LAUNCHER: &str = "victory-bogdy-launcher.exe";
/// That folder, from %LOCALAPPDATA%.
const BOGDY_VERSIONS: &str = "VIctoryBogdy\\launcher\\versions";

/// For the lines that say what was looked for.
pub const NAMES: &str = "vodka.exe, larp.exe, clancy.exe, tequila.exe, victory-amd.exe";

/// The engine of a folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    pub kind: Kind,
    pub exe: &'static str,
}

impl Engine {
    /// The name to say, at the start of a sentence.
    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Vodka => "VODKA",
            Kind::LarpCity => "LarpCity",
            Kind::LarpMoreBetter => "larp-more-better",
            Kind::Larp => "A larp build",
            Kind::Clancy => "Clancy",
            Kind::Tequila => "Tequila",
            Kind::VictoryBogdy => "victory-bogdy",
        }
    }
}

/// An engine and the folder it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub folder: PathBuf,
    pub engine: Engine,
    /// Its launcher keeps several versions, and this is the one it starts.
    pub chosen: bool,
}

/// What a search near a shown folder gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub found: Vec<Found>,
    /// There were more folders than are looked through.
    pub cut: bool,
}

// How far a search goes: this many folders down, this many folders in all, this long.
const DEPTH: usize = 4;
const FOLDERS: usize = 2000;
const TIME: Duration = Duration::from_secs(4);

pub fn engine_names() -> Vec<&'static str> {
    ENGINES.iter().map(|(exe, _)| *exe).collect()
}

/// The engine of exactly this folder.
pub fn engine_in(folder: &Path) -> Option<Engine> {
    let (exe, kind) = ENGINES.into_iter().find(|(exe, _)| folder.join(exe).is_file())?;
    Some(Engine { kind: if kind == Kind::Larp { kind_of_larp(folder) } else { kind }, exe })
}

/// Whose larp.exe it is, by the first line of the BUILD.txt its download carries: LarpCity has
/// it above the engine's folder, larp-more-better beside the engine. Nothing else is trusted.
fn kind_of_larp(folder: &Path) -> Kind {
    for place in [Some(folder), folder.parent()].into_iter().flatten() {
        let Ok(bytes) = fs::read(place.join("BUILD.txt")) else { continue };
        let text = String::from_utf8_lossy(&bytes).to_string();
        match text.trim_start_matches('\u{feff}').split_whitespace().next() {
            Some("LarpCity") => return Kind::LarpCity,
            Some("LarpMoreBetter") => return Kind::LarpMoreBetter,
            _ => {}
        }
    }
    Kind::Larp
}

fn at(folder: &Path) -> Option<Found> {
    let engine = engine_in(folder)?;
    let chosen = engine.kind == Kind::VictoryBogdy && chosen_version(folder).as_deref() == folder.file_name().and_then(|name| name.to_str());
    Some(Found { folder: folder.to_path_buf(), engine, chosen })
}

/// The version the launcher above `launcher\versions\<version>` is set to start.
fn chosen_version(folder: &Path) -> Option<String> {
    let config = fs::read(folder.parent()?.parent()?.join("config.json")).ok()?;
    let config: Value = serde_json::from_slice(&config).ok()?;
    config.get("selected")?.as_str().map(String::from)
}

/// The engine of this folder or of the folder a launcher in it keeps its engine in.
pub fn beside(folder: &Path) -> Vec<Found> {
    match at(folder) {
        Some(found) => vec![found],
        None => ["bin", "app"].into_iter().filter_map(|below| at(&folder.join(below))).collect(),
    }
}

/// The engines victory-bogdy's launcher keeps in the user's profile.
pub fn bogdy(local: Option<&Path>) -> Vec<Found> {
    let Some(local) = local else { return Vec::new() };
    folders_in(&local.join(BOGDY_VERSIONS)).iter().filter_map(|folder| at(folder)).collect()
}

pub fn local_app_data() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// The engines at a folder somebody showed: in it, else below it, else around it. It may be the
/// engine's folder, the launcher's, the one above, or one inside (`data`, `plugins`). A file
/// counts as its folder. `local`: the user's %LOCALAPPDATA%.
pub fn search(shown: &Path, local: Option<&Path>) -> Search {
    let shown = match shown.parent() {
        Some(parent) if shown.is_file() => parent,
        _ => shown,
    };
    let mut search = below(shown, local);
    if search.found.is_empty() {
        // Not for the root of a drive: nothing is guessed from what else lies there.
        let above = shown.ancestors().skip(1).take(3).filter(|folder| folder.parent().is_some());
        search.found = above.map(beside).find(|found| !found.is_empty()).unwrap_or_default();
    }
    search.found = distinct(search.found);
    search
}

/// Looks level by level, so that what is near is found before the limit is reached.
fn below(shown: &Path, local: Option<&Path>) -> Search {
    let started = Instant::now();
    let mut search = Search::default();
    let mut waiting = VecDeque::from([(shown.to_path_buf(), 0)]);
    let mut looked = 0;
    while let Some((folder, depth)) = waiting.pop_front() {
        if looked >= FOLDERS || started.elapsed() > TIME {
            search.cut = true;
            break;
        }
        looked += 1;
        // A runner's own folder is one place: old copies its owner keeps deeper in it are not offered.
        let found = beside(&folder);
        if !found.is_empty() {
            search.found.extend(found);
            continue;
        }
        if folder.join(BOGDY_LAUNCHER).is_file() {
            search.found.extend(bogdy(local));
        }
        if depth < DEPTH {
            waiting.extend(folders_in(&folder).into_iter().map(|below| (below, depth + 1)));
        }
    }
    search
}

/// The folders in a folder, by name. Links to other places are not followed, and Windows' own
/// folders are left out.
fn folders_in(folder: &Path) -> Vec<PathBuf> {
    const NOT: [&str; 4] = ["$recycle.bin", "system volume information", "windows", "node_modules"];
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir() && !kind.is_symlink()))
        .filter(|entry| !NOT.contains(&entry.file_name().to_string_lossy().to_ascii_lowercase().as_str()))
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders
}

/// Each folder once, with the version a launcher starts before its other ones.
pub fn distinct(found: Vec<Found>) -> Vec<Found> {
    let mut kept: Vec<Found> = Vec::new();
    for one in found {
        if !kept.iter().any(|known| same_folder(&known.folder, &one.folder)) {
            kept.push(one);
        }
    }
    kept.sort_by_key(|found| found.engine.kind == Kind::VictoryBogdy && !found.chosen);
    kept
}

/// Whether two paths lead to the same folder.
pub fn same_folder(one: &Path, other: &Path) -> bool {
    match (fs::canonicalize(one), fs::canonicalize(other)) {
        (Ok(one), Ok(other)) => one == other,
        _ => one == other,
    }
}

// Vice Mods VI, an app that starts some of these programs with a loader of its own. It keeps
// that loader in the folder of the game's files and checks its files at every start.
const VICE_MODS_CORE: &str = "vicemods/plugins/vicemods/vise-menu/vise/vise_core.dll";
/// Its note of what it put there, with versions.
const VICE_MODS_NOTE: &str = "vicemods/session/native-plugins.json";

/// The version of the loader Vice Mods VI put into the game's files, when this engine's launcher
/// says where those are and there is one.
pub fn vice_mods_loader(folder: &Path, engine: Engine) -> Option<String> {
    let (file, place) = match engine.kind {
        Kind::Vodka | Kind::Tequila => (folder.join("launcher-config.json"), "/paths/gameDir"),
        Kind::VictoryBogdy => (folder.parent()?.parent()?.join("config.json"), "/game_dir"),
        _ => return None,
    };
    let config: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    let game = Path::new(config.pointer(place)?.as_str()?);
    let version = || {
        let note: Value = serde_json::from_slice(&fs::read(game.join(VICE_MODS_NOTE)).ok()?).ok()?;
        let loader = note.get("plugins")?.as_array()?.iter().find(|plugin| plugin.get("package").and_then(Value::as_str) == Some("vicemods/vise-menu"))?;
        loader.get("version")?.as_str().filter(|version| version.len() <= 20).map(String::from)
    };
    game.join(VICE_MODS_CORE).is_file().then(|| version().unwrap_or_else(|| "version not known".into()))
}

/// Whether a folder is part of what Vice Mods VI keeps, or the game's files with it inside.
pub fn is_vice_mods(folder: &Path) -> bool {
    folder.join(VICE_MODS_CORE).is_file()
        || folder.ancestors().any(|above| above.file_name().is_some_and(|name| name.eq_ignore_ascii_case("vicemods")) && above.parent().is_some_and(|game| game.join(VICE_MODS_CORE).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, LAYOUTS};

    fn folders(root: &Folder, shown: &str) -> Vec<String> {
        let found = search(&root.path(shown), None).found;
        found.iter().map(|one| one.folder.strip_prefix(root.root()).expect("below the root").display().to_string().replace('\\', "/")).collect()
    }

    #[test]
    fn every_layout_is_found_from_each_of_its_folders() {
        for layout in LAYOUTS {
            let root = Folder::layout("find", &layout);
            let shown = [vec!["", layout.root, layout.engine], layout.near.to_vec()].concat();
            for place in shown {
                let search = search(&root.path(place), None);
                assert_eq!(search.found.len(), 1, "{} from '{place}'", layout.name);
                assert!(same_folder(&search.found[0].folder, &root.path(layout.engine)), "{} from '{place}'", layout.name);
                assert_eq!(search.found[0].engine.name(), layout.name, "from '{place}'");
            }
        }
    }

    #[test]
    fn a_larp_exe_is_only_named_by_its_build_file() {
        let root = Folder::new("larp");
        root.put("bin/larp.exe", b"engine");
        let kind = || engine_in(&root.path("bin")).map(|engine| engine.kind);
        assert_eq!(kind(), Some(Kind::Larp));
        // A launcher of that name proves nothing: other larp builds have one too.
        root.put("larp-launcher.exe", b"launcher");
        assert_eq!(kind(), Some(Kind::Larp));
        root.put("BUILD.txt", b"Something else 1.0, not LarpCity\r\n");
        assert_eq!(kind(), Some(Kind::Larp));
        root.put("BUILD.txt", b"LarpCity v1.3.1 - Windows NVIDIA (FULL)\r\n");
        assert_eq!(kind(), Some(Kind::LarpCity));
        root.put("bin/BUILD.txt", b"\xEF\xBB\xBFLarpMoreBetter 0.8.1 for Windows x64\r\n");
        assert_eq!(kind(), Some(Kind::LarpMoreBetter));
    }

    #[test]
    fn several_are_all_given_and_the_nearest_folder_wins() {
        let root = Folder::new("several");
        for file in ["Games/VODKA/app/vodka.exe", "Games/Clancy/bin/clancy.exe", "Games/tequila/tequila.exe"] {
            root.put(file, b"engine");
        }
        assert_eq!(folders(&root, ""), ["Games/Clancy/bin", "Games/VODKA/app", "Games/tequila"]);
        assert_eq!(folders(&root, "Games/Clancy"), ["Games/Clancy/bin"]);
        // Copies of older versions kept in a runner's folder are not the one that is played.
        root.put("Games/VODKA/backups/v0.8.1/app/vodka.exe", b"old engine");
        assert_eq!(folders(&root, "Games/VODKA"), ["Games/VODKA/app"]);
        assert_eq!(folders(&root, "").len(), 3);
        assert_eq!(folders(&root, "Games/VODKA/backups/v0.8.1"), ["Games/VODKA/backups/v0.8.1/app"]);
        // Two engines in one folder are one place.
        root.put("Games/tequila/vodka.exe", b"engine");
        assert_eq!(folders(&root, "Games/tequila"), ["Games/tequila"]);
    }

    #[test]
    fn a_search_stays_near_and_small() {
        let root = Folder::new("bounds");
        root.put("1/2/3/4/clancy.exe", b"engine");
        root.put("far/1/2/3/4/tequila.exe", b"engine");
        assert_eq!(folders(&root, ""), ["1/2/3/4"]);
        assert!(folders(&root, "far/1/2/3").contains(&"far/1/2/3/4".to_string()));
        root.put("other/game/readme.txt", b"no engine near");
        assert!(folders(&root, "other/game").is_empty());

        let wide = Folder::new("wide");
        for number in 0..FOLDERS + 5 {
            std::fs::create_dir(wide.path(&format!("{number:05}"))).expect("a folder");
        }
        wide.put("zz/vodka.exe", b"engine");
        assert_eq!(search(wide.root(), None), Search { found: Vec::new(), cut: true });
    }

    #[test]
    fn the_bogdy_launcher_leads_to_the_versions_it_keeps() {
        let root = Folder::new("bogdy");
        root.put("Downloads/VIctory-Bogdy-Launcher.exe", b"launcher");
        root.put("Local/VIctoryBogdy/launcher/versions/v2.5.0/victory-amd.exe", b"engine");
        root.put("Local/VIctoryBogdy/launcher/versions/v3.1.0/victory-amd.exe", b"engine");
        root.put("Local/VIctoryBogdy/launcher/config.json", br#"{"game_dir": "F:\\g", "selected": "v3.1.0"}"#);
        let local = root.path("Local");
        for shown in ["Downloads", "Downloads/VIctory-Bogdy-Launcher.exe", "Local/VIctoryBogdy", "Local/VIctoryBogdy/launcher"] {
            let found = search(&root.path(shown), Some(&local)).found;
            let versions: Vec<_> = found.iter().map(|one| (one.folder.file_name().and_then(|name| name.to_str()).unwrap_or_default(), one.chosen)).collect();
            assert_eq!(versions, [("v3.1.0", true), ("v2.5.0", false)], "from {shown}");
        }
        assert_eq!(search(&root.path("Local/VIctoryBogdy/launcher/versions/v2.5.0/scripts"), Some(&local)).found.len(), 1);
    }

    #[test]
    fn the_loader_of_vice_mods_vi_is_seen_in_the_games_files() {
        let root = Folder::new("vice-mods");
        root.put("vodka/vodka.exe", b"engine");
        let engine = engine_in(&root.path("vodka")).expect("an engine");
        let theirs = || vice_mods_loader(&root.path("vodka"), engine);
        assert_eq!(theirs(), None);
        let game = root.path("game").display().to_string().replace('\\', "\\\\");
        root.put("vodka/launcher-config.json", format!(r#"{{"paths": {{"gameDir": "{game}"}}}}"#).as_bytes());
        assert_eq!(theirs(), None);
        assert!(!is_vice_mods(&root.path("game")));
        root.put(&format!("game/{VICE_MODS_CORE}"), b"their core");
        assert_eq!(theirs().as_deref(), Some("version not known"));
        root.put(&format!("game/{VICE_MODS_NOTE}"), br#"{"plugins": [{"package": "a/b", "version": "9"}, {"package": "vicemods/vise-menu", "version": "0.9.7"}]}"#);
        assert_eq!(theirs().as_deref(), Some("0.9.7"));
        assert!(is_vice_mods(&root.path("game")));
        assert!(is_vice_mods(&root.path("game/vicemods/plugins/vicemods")));
        assert!(!is_vice_mods(&root.path("vodka")));
    }
}
