//! The names of the files and folders the mod uses inside the game folder.

/// The mod's name as people see it.
pub const TITLE: &str = "AuxVI";
/// What it was called up to 0.4.0: an older copy still says so in its INSTALL.txt.
pub const FORMER_TITLE: &str = "Spotify for GTA VI";
/// The game's program. The folder that has it is the game folder.
pub const GAME_EXE: &str = "vodka.exe";
/// The plugin file.
pub const PLUGIN: &str = "plugins/spotify_radio.asi";
/// The settings file the plugin writes on its first start.
pub const PLUGIN_INI: &str = "plugins/spotify_radio.ini";
/// The folder with the mod's text files and with what the plugin keeps (settings, login, covers).
pub const OWN_FOLDER: &str = "plugins/spotify_radio";
/// The list of what was installed, in the form tools/install.py writes.
pub const MANIFEST: &str = "plugins/spotify_radio/installed.json";
/// Copies of files that were replaced.
pub const BACKUP: &str = "plugins/spotify_radio/backup";
/// Its first line names the version of an unpacked zip.
pub const INSTALL_TXT: &str = "plugins/spotify_radio/INSTALL.txt";
/// The disclaimer as it ships with the mod.
pub const DISCLAIMER_TXT: &str = "plugins/spotify_radio/DISCLAIMER.txt";
/// The loader's settings file.
pub const VISE_INI: &str = "vise.ini";
/// The two files without which the loader does not load anything.
pub const LOADER_FILES: [&str; 2] = ["xinput1_4.dll", "vise_core.dll"];
