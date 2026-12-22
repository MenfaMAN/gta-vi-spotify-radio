# For AI agents: installing Spotify for GTA VI

You are helping someone install this mod. Everything is scripted; follow this page top to bottom.

## What it is

A plugin that puts a Spotify station on the car radio of GTA VI (Xbox Series build 1.0.2.1 run on a
Windows PC under VODKA), with the Spotify library shown in the game's radio menu. It needs the VISE
loader, which the set-up script fetches.

## Before you start

- Windows, Python 3.11 or later, [Rust](https://rustup.rs) (`cargo`), `git`.
- The folder that has `vodka.exe`. Ask the person for it if you cannot find it; do not guess.
- The game must be closed. The scripts refuse to change anything while `vodka.exe` runs.

## Tell the person first

Before you install anything, show the person this and go on only when they say yes:

> Spotify for GTA VI is an unofficial mod with no warranty. It is not made or approved by Spotify,
> Rockstar Games or Take-Two, and its authors are not liable for anything that comes of using it. Using
> it may break Spotify's terms and the game's licence agreement, and Spotify could revoke your key or
> act on your account. It is your decision and your responsibility. The full text is in DISCLAIMER.md.

## Install

```
git clone https://github.com/MenfaMAN/gta-vi-spotify-radio
cd gta-vi-spotify-radio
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
   fills in the form for their Spotify developer app (they tick the terms box and press Save
   themselves; the Client ID is then read off the page), opens the login.
3. They need Spotify Premium. Should the form not fill itself in (a browser other than Chrome, Edge,
   Brave or Opera), the app is made by hand: redirect address `http://127.0.0.1:5588/login`, copy its
   Client ID, press the row again.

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
