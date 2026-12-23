//! The list of what was installed: `plugins/spotify_radio/installed.json` in the game folder.
//!
//! It has the form tools/install.py writes ("app", "test", "at", "files" with "path" and
//! "sha256"), so either tool can take over from the other. What this program adds on top (the
//! version, copies of replaced files, the folders it made, the old vise.ini settings) are extra
//! keys the Python tool does not read.

use crate::names::MANIFEST;
use serde_json::{json, Map, Value};
use std::{fs, path::Path};

/// One installed file.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Where it is, from the game folder, with forward slashes.
    pub path: String,
    /// Its SHA-256 as it was installed.
    pub sha256: String,
    /// The copy of the file that was there before, to put back on removal.
    pub backup: Option<String>,
}

/// What was changed in a vise.ini that was not ours.
#[derive(Clone, Debug, PartialEq)]
pub struct IniChange {
    /// The copy of the file as it was.
    pub backup: String,
    /// The SHA-256 of the file as we left it.
    pub after: String,
    /// The two settings as they were. No value: the line was not there.
    pub was: Vec<(String, Option<String>)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub app: String,
    pub test: bool,
    pub at: String,
    pub version: Option<String>,
    pub accepted: bool,
    pub files: Vec<Entry>,
    /// The folders made while installing. Not there in a list the Python tool wrote.
    pub folders: Option<Vec<String>>,
    pub vise_ini: Option<IniChange>,
}

impl Manifest {
    pub fn new(app: &Path) -> Manifest {
        Manifest { app: app.display().to_string(), ..Manifest::default() }
    }

    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.files.iter().find(|entry| same(&entry.path, path))
    }

    /// Adds the entry, or puts it in the place of the one with the same path.
    pub fn set(&mut self, entry: Entry) {
        match self.files.iter_mut().find(|old| same(&old.path, &entry.path)) {
            Some(old) => *old = entry,
            None => self.files.push(entry),
        }
    }

    pub fn forget(&mut self, path: &str) {
        self.files.retain(|entry| !same(&entry.path, path));
    }

    /// Whether the plugin itself is on the list (and not only the loader).
    #[cfg(test)]
    pub fn has_mod(&self) -> bool {
        self.entry(crate::names::PLUGIN).is_some()
    }

    pub fn note_folder(&mut self, path: &str) {
        let folders = self.folders.get_or_insert_with(Vec::new);
        if !folders.iter().any(|known| same(known, path)) {
            folders.push(path.to_string());
        }
    }
}

/// Whether two paths from the game folder name the same file.
pub fn same(one: &str, other: &str) -> bool {
    one.replace('\\', "/").eq_ignore_ascii_case(&other.replace('\\', "/"))
}

pub fn parse(text: &str) -> Result<Manifest, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let list = value.get("files").and_then(Value::as_array).ok_or("it has no list of files")?;
    let mut files = Vec::new();
    for item in list {
        let path = word(item, "path").ok_or("a file in it has no path")?;
        files.push(Entry { path, sha256: word(item, "sha256").unwrap_or_default().to_lowercase(), backup: word(item, "backup") });
    }
    Ok(Manifest {
        app: word(&value, "app").unwrap_or_default(),
        test: value.get("test").and_then(Value::as_bool).unwrap_or(false),
        at: word(&value, "at").unwrap_or_default(),
        version: word(&value, "version"),
        accepted: value.get("disclaimer_accepted").and_then(Value::as_bool).unwrap_or(false),
        files,
        folders: value.get("folders").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(String::from).collect()),
        vise_ini: value.get("vise_ini").and_then(ini_change),
    })
}

fn word(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(String::from)
}

fn ini_change(value: &Value) -> Option<IniChange> {
    let was = value.get("was")?.as_object()?;
    Some(IniChange {
        backup: word(value, "backup")?,
        after: word(value, "after").unwrap_or_default(),
        was: was.iter().map(|(key, old)| (key.clone(), old.as_str().map(String::from))).collect(),
    })
}

pub fn render(manifest: &Manifest) -> String {
    let files: Vec<Value> = manifest.files.iter().map(entry_value).collect();
    let mut value = json!({ "app": manifest.app, "test": manifest.test, "at": manifest.at, "files": files, "disclaimer_accepted": manifest.accepted });
    if let Some(version) = &manifest.version {
        value["version"] = json!(version);
    }
    if let Some(folders) = &manifest.folders {
        value["folders"] = json!(folders);
    }
    if let Some(change) = &manifest.vise_ini {
        let was: Map<String, Value> = change.was.iter().map(|(key, old)| (key.clone(), json!(old))).collect();
        value["vise_ini"] = json!({ "backup": change.backup, "after": change.after, "was": was });
    }
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

fn entry_value(entry: &Entry) -> Value {
    let mut value = json!({ "path": entry.path, "sha256": entry.sha256 });
    if let Some(backup) = &entry.backup {
        value["backup"] = json!(backup);
    }
    value
}

/// The list in the game folder. Nothing when there is none. An error when it cannot be read.
pub fn read(app: &Path) -> Result<Option<Manifest>, String> {
    let path = app.join(MANIFEST);
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(|error| error.to_string())?;
    parse(text.trim_start_matches('\u{feff}')).map(Some)
}

pub fn write(app: &Path, manifest: &Manifest) -> Result<(), String> {
    let path = app.join(MANIFEST);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    fs::write(&path, render(manifest)).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As tools/install.py writes it (json.dumps with indent=1).
    const FROM_PYTHON: &str = r#"{
 "app": "D:\\Games\\VODKA\\app",
 "test": false,
 "at": "2026-12-01 20:15:00",
 "files": [
  {
   "path": "xinput1_4.dll",
   "sha256": "AA11"
  },
  {
   "path": "plugins/spotify_radio.asi",
   "sha256": "bb22"
  }
 ]
}"#;

    #[test]
    fn reads_what_the_python_tool_writes() {
        let manifest = parse(FROM_PYTHON).expect("a good list");
        assert_eq!(manifest.app, "D:\\Games\\VODKA\\app");
        assert_eq!(manifest.at, "2026-12-01 20:15:00");
        assert_eq!(manifest.files.len(), 2);
        assert_eq!(manifest.files[0].sha256, "aa11");
        assert!(manifest.has_mod());
        assert!(!manifest.accepted);
        assert_eq!(manifest.version, None);
        assert_eq!(manifest.folders, None);
        assert_eq!(manifest.entry("plugins\\Spotify_Radio.asi").map(|entry| entry.sha256.as_str()), Some("bb22"));
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let mut manifest = parse(FROM_PYTHON).expect("a good list");
        manifest.version = Some("0.1.4".into());
        manifest.accepted = true;
        manifest.note_folder("plugins");
        manifest.note_folder("Plugins");
        manifest.set(Entry { path: "xinput1_4.dll".into(), sha256: "cc33".into(), backup: Some("plugins/spotify_radio/backup/1/xinput1_4.dll".into()) });
        manifest.vise_ini = Some(IniChange {
            backup: "plugins/spotify_radio/backup/1/vise.ini".into(),
            after: "dd44".into(),
            was: vec![("enable_overlay".into(), Some("true".into())), ("frame_gen_compat".into(), None)],
        });
        let back = parse(&render(&manifest)).expect("our own writing");
        assert_eq!(back, manifest);
        assert_eq!(back.files.len(), 2);
        assert_eq!(back.folders.as_deref(), Some(&["plugins".to_string()][..]));
    }

    #[test]
    fn the_python_tool_can_read_ours() {
        let manifest = parse(FROM_PYTHON).expect("a good list");
        let value: Value = serde_json::from_str(&render(&manifest)).expect("json");
        assert!(value["files"][0]["path"].is_string());
        assert!(value["files"][0]["sha256"].is_string());
        assert!(value["at"].is_string());
        assert!(value["test"].is_boolean());
    }

    #[test]
    fn a_broken_list_is_an_error_not_an_empty_one() {
        assert!(parse("{").is_err());
        assert!(parse("{\"app\": \"x\"}").is_err());
        assert!(parse("{\"files\": [{\"sha256\": \"aa\"}]}").is_err());
    }

    #[test]
    fn forgets_an_entry() {
        let mut manifest = parse(FROM_PYTHON).expect("a good list");
        manifest.forget("plugins/spotify_radio.asi");
        assert!(!manifest.has_mod());
        assert_eq!(manifest.files.len(), 1);
    }
}
