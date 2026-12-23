# The set-up program

`Spotify-for-GTA-VI-Setup.exe` is one small program with one window. It finds your game folder,
shows what is there, and installs, updates or removes the mod. The zip stays the other way to
install: unpack it beside `vodka.exe`, as the main README says.

| Ready to install | The loader is missing |
| --- | --- |
| ![The window with a game folder that is ready](pictures/fresh.png) | ![The window offering to fetch the loader](pictures/missing-loader.png) |
| **Before the first install** | **Remove** |
| ![The disclaimer with its box to tick](pictures/disclaimer.png) | ![The page that says what removing does](pictures/remove.png) |

It is a plain Windows program written in Rust: no web view, no .NET, no installer framework, and
it asks for no admin rights. The program itself is about 0.4 MB. The plugin inside it makes up
the rest of the file (2.75 MB with version 0.1.4).

## What it does

- **Finds the game folder**: a running game or launcher, the place VODKA's own installer noted
  in the registry, shortcuts to VODKA on the desktop and in the Start menu, the folder the
  program lies in. Otherwise press Browse, or drop the folder on the window. The right folder is
  the one that has `vodka.exe`. The folder above it will do as well.
- **Shows six checks**, looked at again every second: `vodka.exe` is there, the game is closed,
  the VISE loader is there and from which bundle, `vise.ini` keeps frame generation on, whether
  the mod is installed and in which version, and which version this program carries.
- **One main button**: Install, Update or Reinstall, whichever fits. Before the first install
  into a folder the disclaimer is shown, and nothing is installed until its box is ticked.
- **Get the loader**: shown only when the loader is missing. It downloads
  `VISE-Runner-Bundle-0.9.5-windows-x64.zip` from
  `https://github.com/letilav0/VISE/releases/download/v0.9.5/`, checks its SHA-256
  (`d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e`) before anything is
  unpacked, and puts the same files in place as `tools/install.py` does. This is the only time
  the program uses the network.
- **Remove**: takes out what was put in and puts back what was replaced. Your settings, your
  Spotify login and the covers stay, unless you tick "Also remove my settings and login".
- **Check my setup**: looks again and says in one sentence what to do next.

Nothing is changed while `vodka.exe` runs.

## What it touches, and what it never does

It writes only inside the game folder you chose:

| What | Where |
| --- | --- |
| The plugin | `plugins\spotify_radio.asi` |
| Licence, disclaimer, install notes | `plugins\spotify_radio\*.txt` |
| The list of what was installed | `plugins\spotify_radio\installed.json` |
| Copies of files it replaced | `plugins\spotify_radio\backup\<date-time>\` |
| Two settings in `vise.ini` | `enable_overlay = false` and `frame_gen_compat = safe`, changed in place. The old file is kept in the backup folder. A missing `vise.ini` is written new. |
| The loader, only when you press Get the loader | `xinput1_4.dll`, `vise_core.dll`, `ViceHook.dll`, `profiles\1.0.2.1.json`, `profiles\natives.1.0.2.1.json`, `licenses\VISE-*.txt` |

It never touches saves, the game's own files, or any file it did not place. It reads the
registry and shortcut files to find the game and writes to neither. It does not start or close
the game, does not ask for an account or a password, and sends nothing anywhere.

Removing follows the list:

- The plugin and its text files go.
- A loader file goes only if this program (or `tools/install.py`) placed it, if it was not
  changed since, and if no other plugin lies in `plugins\`. What it replaced comes back.
- `vise.ini` comes back as it was. If you edited it after the install, only the two settings go
  back and your edits stay.
- Folders that were made for the install go when they are empty again.
- A mod that was unpacked from the zip by hand has no list. Its four files are then removed by
  their names.

The list has the form `tools/install.py` writes, with a few keys added that the Python tool does
not read. Both tools write it into the game folder, so either one can update or remove what the
other installed. One difference is left: the Python tool does not put the old `vise.ini`
settings back.

## Windows will warn about it

The program is not signed: the project has no code-signing certificate. Windows SmartScreen
therefore shows "Windows protected your PC" the first time it is started. "More info" and then
"Run anyway" starts it. If you would rather not, use the zip: it holds the same plugin and needs
no program to be run.

## Building it

You need Rust (https://rustup.rs) on Windows, and the mod's download zip (or a build of your
own, laid out the same way: `plugins/spotify_radio.asi` and the three text files in
`plugins/spotify_radio/`).

    python installer/make.py --payload gta-vi-spotify-radio-0.1.4.zip

That builds `target/release/Spotify-for-GTA-VI-Setup.exe`, looks through it for this PC's user
name and home folder, and prints its size and SHA-256. Pass `--wait` to start once the game is
closed, `--jobs N` to build fewer parts at once.

How the mod gets inside: `build.rs` reads the environment variable `RADIO_PAYLOAD`, the folder
with the files, and the program includes their bytes. The version is the first line of the
payload's `INSTALL.txt`, or `RADIO_VERSION`. By hand it is:

    cd installer
    RADIO_PAYLOAD=/path/to/unpacked/zip cargo build --release

Built without `RADIO_PAYLOAD` the program still works as a checker and remover. Its last check
then says "There is no plugin inside this installer", and Install stays off.

`setup.manifest` is linked into the program. It tells Windows to run it without admin rights and
to let it scale itself on each monitor.

## Without the window

For scripts, and for checking the program itself:

    Spotify-for-GTA-VI-Setup.exe --check <game folder>
    Spotify-for-GTA-VI-Setup.exe --install <game folder> --accept-disclaimer
    Spotify-for-GTA-VI-Setup.exe --remove <game folder> [--settings-too]
    Spotify-for-GTA-VI-Setup.exe --get-loader <game folder> [--from <the bundle's zip>]
    Spotify-for-GTA-VI-Setup.exe --find
    Spotify-for-GTA-VI-Setup.exe --version
    Spotify-for-GTA-VI-Setup.exe --folder <game folder>          (the window, on that folder)
    Spotify-for-GTA-VI-Setup.exe --picture <out.png> [--state <name>] [--scale 1.5]

Lines start with `OK`, `MISSING`, `NOTE` or `DO`, as those of `tools/setup.py` do. From `cmd`,
start it with `start /wait` to wait for it and see its lines. The program ends with:

| Number | Meaning |
| --- | --- |
| 0 | All went well. For `--check`: the mod is installed and ready. |
| 1 | The command was not understood. |
| 2 | `--check`: not ready yet. `--picture`: some text does not fit its room. |
| 3 | The game is running. Nothing was changed. |
| 4 | The folder has no `vodka.exe`. |
| 5 | There is no plugin inside this installer. |
| 6 | The disclaimer was not accepted (`--accept-disclaimer`). |
| 7 | The VISE loader is missing. |
| 8 | The download failed, or was not the file it should be. |
| 9 | A file could not be read or written. |

`--picture` draws the window into a PNG without showing it, in a made-up state: `fresh`,
`installed`, `missing-loader`, `update`, `running`, `no-folder`, `wrong-folder`, `no-plugin`,
`downloading`, `disclaimer`, `disclaimer-end`, `remove`. It says whether every text fits its
room. The pictures above were made that way.

## Testing

    cd installer
    SETUP_TEST_DIR=<a scratch folder> cargo test

The tests work on made-up game folders with a dummy `vodka.exe`: the folder checks, the
`vise.ini` editing, the list, install, update and remove round trips, the hash check of the
download, the zip reader, and the drawing of every state at 100% to 200%. With
`SETUP_TEST_BUNDLE=<the bundle's zip>` one more test unpacks the real bundle.

`tools/window_test.py <exe> <test game folder> <folder for pictures>` opens the real window on a
test folder, presses its buttons through an install and a removal, saves a picture of each step
and checks that the folder is the same afterwards as before. Never give it the real game folder.

## What is where

| File | What it holds |
| --- | --- |
| `src/checks.rs` | Looking at a folder: the six checks, the main button's word, the next step |
| `src/install.rs` | Install, update, remove, unpacking the loader, backups |
| `src/manifest.rs` | The list of installed files |
| `src/ini.rs` | Changing single settings of `vise.ini` |
| `src/loader.rs`, `src/zip.rs`, `src/hash.rs` | The download, its hash, reading the bundle |
| `src/find.rs` | Finding the game folder, telling whether the game runs |
| `src/ui.rs`, `src/canvas.rs`, `src/text.rs` | Drawing the pages |
| `src/window.rs`, `src/picker.rs` | The window, the mouse and the keys, the folder picker |
| `src/headless.rs` | The commands without the window |

## Not done

- The exe file has no icon of its own in Explorer (the window and the taskbar show one).
- Screen readers get the window's title only: the page is drawn by the program itself. The keys
  work throughout: Tab, Enter, Space, Esc, and the arrows in the disclaimer.
- English only.
