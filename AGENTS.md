# For AI agents: installing AuxVI

You are helping someone install this mod. Everything is scripted; follow this page top to bottom.

## What it is

A plugin that puts a Spotify station on the car radio of GTA VI (Xbox Series build 1.0.2.1 run on a
Windows PC), with the Spotify library shown in the game's radio menu. It needs the VISE
loader, which the set-up script fetches.

## Before you start

- Windows. The folder of the runner's engine program (`vodka.exe`, `larp.exe`, `clancy.exe`, `tequila.exe` or
  `victory-amd.exe`; not the launcher): `AuxVI-Setup.exe --check "<folder>"` finds it from a folder near it. Ask the
  person if you cannot find it; do not guess. "The engine's folder" below is this one.
- The game must be closed: check that the engine program does not run, and change nothing while it does.
- For "Install from the release" nothing else is needed. For "Build and install from the source":
  Python 3.11 or later, [Rust](https://rustup.rs) (`cargo`) and `git`.

## Tell the person first

Before you install anything, show the person this and go on only when they say yes:

> AuxVI is an unofficial mod with no warranty. It is not made or approved by Spotify,
> Rockstar Games or Take-Two, and its authors are not liable for anything that comes of using it. Using
> it may break Spotify's terms and the game's licence agreement, and Spotify could revoke your key or
> act on your account. It is your decision and your responsibility. The full text is in DISCLAIMER.md.

## Install from the release

The usual way: no build, a few files copied. Do the steps in order and stop at the first that fails.

The release also carries `AuxVI-Setup.exe`, which does steps 1 to 4 by itself and can be
run without its window: `--check "<folder>"` says what is there and what is missing,
`--get-loader "<folder>"` fetches the loader (hash checked), `--install "<folder>" --accept-disclaimer`
installs, `--remove "<folder>"` takes it out again. Check the file's SHA-256 against the asset's
`digest` first, and pass `--accept-disclaimer` only after the person has read the disclaimer and
said yes. Its exit code is 0 when all is well. If it will not run, do the steps by hand:

1. **The loader.** The engine's folder must hold VISE (`xinput1_4.dll`, `vise_core.dll`,
   `vise.ini`). If it does not, download
   `https://github.com/letilav0/VISE/releases/download/v0.9.5/VISE-Runner-Bundle-0.9.5-windows-x64.zip`,
   check that its SHA-256 is `d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e`
   before unpacking anything, and install it as the README inside the bundle says. Keep a copy of any
   `xinput1_4.dll` that was there before.
2. **The mod.** Ask `https://api.github.com/repos/MenfaMAN/auxvi/releases/latest` for the newest release.
   Download its one asset (`auxvi-<version>.zip`) and check the file's SHA-256 against
   the asset's `digest` in that answer. Unpack it into the engine's folder, so that the
   plugin lies at `plugins\spotify_radio.asi` and its texts in `plugins\spotify_radio\`. The zip
   holds no settings: unpacking a newer one over an older one is the update.
3. **Two settings.** In `vise.ini`, under `[vise]`, have `enable_overlay = false` and
   `frame_gen_compat = safe` (keep a copy of the file as it was). With the loader's overlay on, the
   game's frame generation goes off; the mod needs no overlay.
4. **Check.** `plugins\spotify_radio.asi` is there and is the size the zip said; no game was
   started by you. Tell the person it works at once with the Spotify app open on the PC (what the app
   plays is on the car's Spotify station); "Connecting Spotify" below is for their library inside the
   game.

To remove it: delete `plugins\spotify_radio.asi`, `plugins\spotify_radio.ini` and the folder
`plugins\spotify_radio` (ask first whether their settings and login in that folder should go too).

## Build and install from the source

```
git clone https://github.com/MenfaMAN/auxvi
cd auxvi
python tools/setup.py --app "<the folder that has vodka.exe>"
```

`setup.py` downloads the VISE runner bundle 0.9.5 and checks it against its release hash, builds the
plugin, writes `local.json`, and installs. Each line it prints starts with `OK`, `DO` or `MISSING`; exit
code 0 means the mod is installed. On `MISSING`, do what the line says and run it again: it is safe to
repeat.

- `python tools/setup.py --check` says what is there and what is missing, and changes nothing.
- `python tools/setup.py --app "..." --demo` installs with the demo library on: the panel can be looked
  at in the game without Spotify. Run it again without `--demo` for the real thing.
- `python tools/install.py status` lists every installed file with its state.
- `python tools/install.py uninstall` removes exactly the files that were installed
  (`--purge`: the settings too).

## Connecting Spotify: the person does this, in the game

Tell them, in these words or your own:

1. Start the game, get in a car, hold the radio button (D-pad Left) and go to the Spotify tile.
2. The panel under the radio bar opens on **Settings**. Its first two rows, *Spotify player* and
   *Spotify library*, each have one button (`X` on the pad, `P` on the keyboard). Every press does the
   next step and says what to do: it opens the right web page, takes the key they copied there,
   shows the two ways of making their Spotify developer app (by themselves, step by step, or with
   the form filled in for them: the terms box and Save are theirs either way), opens the login.
3. They need Spotify Premium. By hand the app needs the redirect address
   `http://127.0.0.1:5588/login`; its Client ID is copied and the row pressed again.

## Rules

- Never ask for, type, read or store the person's Spotify password, API key, Client ID or login file
  (`soloist/data`, `soloist/library.json`, `soloist/client_id.txt`). The in-game page takes what it
  needs from their clipboard and clears it.
- Do not edit the game's files. The install only adds files beside `vodka.exe` and records them in
  `installed.json`.
- Keep `vise.ini` as installed (`enable_overlay = false`, `frame_gen_compat = safe`): the loader's
  overlay turns frame generation off.
- The plugin works on game build 1.0.2.1 only and switches itself off on any other. Do not patch it to
  load elsewhere.
- Single player only.

## If something is off

- `vise.log` beside `vodka.exe` has the plugin's lines, each starting with `spotify_radio:`.
- No Spotify tile on the radio: `python tools/install.py status`; every line should say `ok`.
- "Set up the Spotify player in Settings" on the radio: step 2 above has not been finished.
- Settings are in `plugins\spotify_radio.ini` beside `vodka.exe`; `python tools/install.py install`
  writes it anew from `local.json`'s `"settings"`, so lasting changes go there.
- Subtitles for podcasts, keys, colours and the rest: see `README.md`.
