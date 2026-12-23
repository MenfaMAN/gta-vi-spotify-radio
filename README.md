# Spotify for GTA VI

[![Latest release](https://img.shields.io/github/v/release/MenfaMAN/gta-vi-spotify-radio?label=release&color=ff6eb4)](https://github.com/MenfaMAN/gta-vi-spotify-radio/releases/latest)
[![Licence: AGPL-3.0-only](https://img.shields.io/badge/licence-AGPL--3.0--only-555)](LICENSE)

**Play your Spotify in GTA VI (GTA 6): your playlists, albums and podcasts on the in-game car radio,
with your library inside the game's own radio menu. A free, open-source mod.**

**[Website](https://menfaman.github.io/gta-vi-spotify-radio/)** · **[Download the latest release](https://github.com/MenfaMAN/gta-vi-spotify-radio/releases/latest)** · [Install](#install) · [What you get](#what-you-get) · [Controls](#controls)

Hold the radio button, land on the Spotify tile, and your library opens right under the radio bar:
covers, playlists, podcasts, albums, what is playing. Pick with the triggers, keep driving. The sound
comes out of the car like any other station, with the lyrics of the song in time on the game's own
subtitle line, and subtitles for podcast episodes.

![Spotify for GTA VI: Home, with what you played lately, under the game's radio menu](docs/media/home.jpg)

![Walking the Spotify library with the pad in GTA VI](docs/media/demo.gif)

> **Unofficial, and at your own risk.** This mod is not made or approved by Spotify, Rockstar Games or
> Take-Two. It comes with no warranty, its authors are not liable for anything that comes of using it,
> and what happens to your Spotify account and your copy of the game is your own responsibility. Read
> the [disclaimer](DISCLAIMER.md) before you install; installing means you accept it.

**Two ways to use it, and you can start with the first:**

- **Nothing to set up.** Have the Spotify app open on the PC. Tune the car to the Spotify station and
  whatever the app plays comes out of the car radio instead of your speakers, with its cover, pause,
  next and previous in the radio menu, and lyrics if you switch them on. You pick the music in the
  Spotify app.
- **Your library inside the game.** Connect your account once, on the Settings page in the radio
  menu (a few minutes on Spotify's developer page, which it leads you through). Then your playlists,
  albums, podcasts and what you played lately are in the radio menu with their covers, picked with
  the pad, and the Spotify app need not be open.

## Install

**With the set-up program.** Take `Spotify-for-GTA-VI-Setup.exe` from
[Releases](https://github.com/MenfaMAN/gta-vi-spotify-radio/releases/latest) and run it with the game closed. It finds the
folder that has `vodka.exe` (or you show it), says what is there and what is missing, fetches the VISE
loader if you have none, and installs, updates or removes the mod. One small window, no admin rights.
Windows will warn that it does not know the publisher: the program is not signed (a certificate costs
money this project does not have). Its source is in [`installer/`](installer); if you would rather
not run it, use the zip.

![The set-up program](installer/pictures/fresh.png)

**With the zip.** With the game closed:

1. **Have the VISE loader** in the folder that has `vodka.exe`:
   [runner bundle 0.9.5](https://github.com/letilav0/VISE/releases/tag/v0.9.5) (see
   [What you need](#what-you-need)).
2. **Unpack the zip.** Take `gta-vi-spotify-radio-<version>.zip` from
   [Releases](https://github.com/MenfaMAN/gta-vi-spotify-radio/releases/latest) and unpack it into that same folder. An
   update is the same: unpack the newer zip over the old files; your settings and your login stay.

**Then play.** Open the Spotify app on the PC, start the game, get in a car, hold the radio button and
go to the Spotify tile: what the app plays is on the radio. For your library inside the game, go to
**Settings** in the panel and connect your account, once
([the steps in full](#connect-spotify-once-in-the-game)).

The zip holds the plugin (`plugins/spotify_radio.asi`), the licence, the disclaimer and an `INSTALL.txt`
with the same steps. It holds no settings file: the plugin writes `plugins/spotify_radio.ini` with the
defaults at its first start, and an update leaves yours alone. If you play with frame generation, have
`enable_overlay = false` and `frame_gen_compat = safe` in `vise.ini`. The zip is made by
`python tools/release.py` from this source; the release page gives its SHA-256.

## Install it with an AI agent

Paste this to your AI agent, with your own folder in it. It installs the ready-made download, so
nothing has to be built and no Rust or Python is needed:

```
Install the "Spotify for GTA VI" mod from https://github.com/MenfaMAN/gta-vi-spotify-radio on this PC: read AGENTS.md there
and follow "Install from the release" for my game folder "<the folder that has vodka.exe>", with the game
closed. Show me the disclaimer first, then tell me what to do in the game to connect my Spotify account.
```

Or do it yourself: [Install](#install) above is a zip to unpack, and
[Build it from the source](#build-it-from-the-source) is three commands.

> The pictures are the
> plugin's demo mode (`demo = yes`): a library of well-known songs, albums and
> shows that is nobody's account, with nothing playing. Their covers are loaded from a public music
> catalogue when the demo is looked at and belong to their owners; none are kept in this project. The
> show with the subtitles, *Ideas at Idle*, is made up for the demo. With your account you see your own
> library.

## What you get

- **Works with nothing set up.** With the Spotify app open on the PC, the station plays what the app
  plays: the app is turned down on your speakers while you listen in the car and gets its volume
  back when you tune away, switch the radio off or leave the game. The radio menu shows what plays
  with its cover, and pauses and skips it. If the app is only the remote for another device (your
  phone, a speaker), there is nothing on the PC to take: play on the PC. `spotify_app = no` in the
  settings file switches this off.
- **A Spotify station on the radio wheel.** Whatever your account plays, played by Spotify's own
  headless player and fed through the game's radio engine, with the car's acoustics and the game's radio
  volume. Your speakers stay silent for it; only the game plays it.
- **A Home page like Spotify's own.** The menu opens on it: the albums and playlists you played last as
  tiles, then shelves of your playlists, shows and albums, on a tint of the first cover's colour.
  (Spotify gives apps no suggestions and none of its "made for you" mixes, so Home has none; a mix
  you played lately still shows among the tiles, by the name its public page gives.)
- **Your library in the radio menu.** Playlists, Liked Songs, saved podcasts and albums as a grid of
  covers; open one for its songs or episodes, with Play and Shuffle. A now-playing card with cover,
  progress and time sits next to it. It appears by itself when the menu is on the station and goes away
  with it.
- **Search.** A kind of its own in the same panel: a strip of letters walked with the triggers, and
  what Spotify finds under it as covers (songs, albums, playlists, podcasts), to play or open.
- **Shuffle, repeat, the queue and your devices.** Three chips above the cover flip shuffle and repeat
  and open the devices of your account, to move the music to another one and back to the car. What
  comes next is shown under what is playing, and a held `X` on a song adds it to the queue.
- **A Spotify app on the game's phone (off as it comes).** A tile on the phone's home screen opens
  the app inside the phone's own screen, in the car and on foot: the game itself draws the page on
  the glass, lit and slanted as the phone is held and behind the thumb. It is laid out as a music
  app on a phone is: a bar at the foot with Home, Search and Your Library, a small bar of what
  plays that opens its own page (cover, progress, shuffle, previous, pause, next, repeat, the
  devices of your account, what comes next), a keyboard on the glass for Search. The D-pad moves,
  A takes, B goes back level by level and out to the home screen, where the highlight is on the
  Spotify tile again. While the app is open the home screen's tiles, its Reminders box and the name
  under the tiles are taken away, and the game's list of prompts says SELECT and BACK, as it does
  in the phone's own apps, in place of the home screen's three; all of it is put back when you
  leave. The tile is added through VISE: no changed runner. Switch it on with
  `phone = yes` in `plugins\spotify_radio.ini`. Known: the phone's line of time and weather stays
  at the top of the glass, as a phone's status bar does (the game draws it itself and nothing was
  found that takes it away); after B the highlight is seen to step from the first tile to the
  Spotify tile for about half a second; raised while one of the game's own notices is up (seen
  right after loading), the phone opens that notice's app and has no home screen: put it away and
  raise it again; and it was tried with the keyboard only, not with a controller. On a game build
  the plugin does not know (`phone_inside = no` does the same) the page is laid over the picture
  where the phone is instead, and is not drawn while the phone cannot be found.
- **Podcasts, with what you have heard.** Your saved shows and their episodes, newest first, each with
  its length and how far you got.
- **Lyrics for songs.** The words of the song that plays, line by line in time with it, on the
  game's own subtitle line. Spotify does not hand its lyrics to other programs, so they come from
  [LRCLIB](https://lrclib.net), a free collection kept by its community: when a song starts, its
  title, first artist and length are asked there (nothing else, and nothing when the setting is
  off), and what comes back is kept on your PC. A song LRCLIB does not have in time shows nothing.
  **Off until you switch it on:** the **Subtitles** row of the settings chooses podcasts, podcasts
  and songs, songs, or off.
- **Subtitles for podcasts.** Give the plugin `.srt` files for a show and its episodes get subtitles
  in time with the speech, on the game's own subtitle line, with a coloured speaker name as the game
  writes its own characters.
- **A settings page in the same menu.** Connect your account from inside the game: the page says what
  is still missing and its button does the next step (opens the right web page, takes the key you
  copied there, fills in the form for your Spotify app, opens the login). On the same page: subtitles on or off, a volume boost,
  how much of the game shows through the panel, its colour, and whether a held trigger keeps moving.
  What you set is kept between sessions.
- **Made for the pad.** The left thumb holds the radio menu open, so everything else is on the right
  hand: triggers move, X picks, Y goes back. Or pull both triggers once and let go: the panel stays, and
  the D-pad moves in it in four directions, A picks, B goes back. Keyboard keys exist for all of it.
- **Light.** No browser is run beside the game. Inside the game the plugin holds 3 to 4 MB of memory
  before its panel is first opened, 8 to 15 MB while the panel is open and 4 to 6 MB once it is closed
  again, and it leaves no pictures with the game while none is shown, beyond a few hundred bytes and
  the phone app's small icon. With your account connected, Spotify's own player beside the game holds
  30 to 41 MB; with nothing set up, the only extra is the Spotify app you have open anyway. All of it
  measured on one PC: see [Memory](#memory).
- **Frame generation left alone.** Nothing is drawn over the game from outside. The panel is handed to
  the game as textures and drawn by the game's own UI pass, so DLSS frame generation and frame pacing
  keep running as before.

| | |
| --- | --- |
| ![Your Spotify playlists in the GTA VI radio menu](docs/media/library.jpg) | ![The Spotify settings page in the radio menu](docs/media/settings.jpg) |
| Your playlists | Settings and the account set-up, in the game |
| ![A Spotify playlist opened in GTA VI](docs/media/playlist.jpg) | ![Spotify albums in the GTA VI radio menu](docs/media/albums.jpg) |
| A playlist, opened | Your albums |
| ![Spotify podcasts in GTA VI](docs/media/podcasts.jpg) | ![Episodes of a podcast](docs/media/podcast.jpg) |
| Your podcasts | A podcast's episodes, with what you have heard |

![The lyrics of the song that plays, on the game's own subtitle line](docs/media/lyrics.jpg)

![Podcast subtitles on the game's own subtitle line](docs/media/subtitles.jpg)

## Memory

Measured inside the running game on one PC (game build 1.0.2.1, VODKA 0.9.1, 23 December 2026), with an
account connected, Spotify's own player as the sound and the phone app switched on. The plugin counts
its own memory and writes it to `vise.log` (the lines that start with `memory`). How it counts, what is
not in the figures and which figure was read in which launch is in [MEMORY.md](MEMORY.md).

| When | RAM the plugin holds inside the game | Pictures the plugin has given the game (VRAM) |
| --- | --- | --- |
| Loaded, the radio on another station | 4.0 MB | 0.14 MB: the phone app's icon |
| Tuned in, panel not opened yet | 4.1 MB | 0.14 MB |
| Panel open on Home | 11 to 12 MB | 4.8 MB; up to 13.8 MB for a moment while covers arrive |
| Panel open, after playlists, podcasts, albums and a search | 15 MB (20.5 MB at the most, for a moment) | 4.8 MB; up to 13.8 MB while pages change quickly |
| Panel closed for 8 seconds | 5.7 MB | 0.14 MB, of which the panel's own pictures are 256 bytes |
| Phone app open | 8 to 10 MB | 4.2 MB: the page twice (a changed page is shown as the other picture) and the icon |
| Phone put away for 8 seconds | 5 to 6 MB | 0.14 MB |
| **As the mod comes** (phone app off, no account connected, the Spotify app as the sound): driving, panel closed | 2.8 MB | none |
| As the mod comes: panel open on Home | 8.3 MB | 4.6 MB |
| As the mod comes: panel closed for 8 seconds | 3.7 MB | 256 bytes |

- **RAM** is every byte the plugin's own code holds in the game. Not in it: the plugin's file itself
  (4.1 MB), its 12 threads (0.2 MB of stack in use) and what Windows' own parts use when the plugin
  calls them.
- **VRAM** is counted as the pixels the plugin hands to the game: the panel is pictures the game draws,
  so it costs video memory while it is shown and next to none while it is not. With the phone app off,
  as it comes, the icon is not there and a closed panel leaves 256 bytes (the last three rows: read in
  the game with the release file itself, under Vice Mods VI's app). What the game does with video memory it no longer needs cannot be seen from the
  plugin; Windows' own counter did not show it handed back within ten seconds.
- **Opening the panel** after it was closed for more than 8 seconds paints it again: 10 to 16 ms, less
  than half of one frame at 30 frames a second. Frame generation kept running.
- **Beside the game**, with your account connected: Spotify's own player, 30 MB of private memory as
  Windows counts it in these launches (41 MB on an earlier day, playing in a car). With nothing set up
  there is no such player: the sound is the Spotify app you have open, whose memory is its own, and a
  helper of 2 MB runs beside the game (read on an earlier day).
- The figures are from launches of this version's own build on the evening of 23 December 2026: one
  for the panel's rows, three more for the phone's.

## Controls

All of this is while the radio menu is held open on the station (D-pad Left).

| Pad | Keyboard | Does |
| --- | --- | --- |
| `LT` `RT` | `,` `.` | Move the highlight (hold a trigger to keep moving) |
| `X` | `P` | Open or play what is highlighted; on the now-playing card: pause |
| `Y` | `Home` | Back; on the grid: next kind (Home, Playlists, Podcasts, Albums, Settings, Search) |
| hold `X` on a song | | Add it to the queue |
| hold `X` + `LT` `RT` | `PageUp` `PageDown` | Previous / next track |
| hold `Y` + `LT` `RT` | `[` `]` | Volume |
| hold `Y` | | Leap to the next row or shelf, and on again while it is held |
| `LT` + `RT` together | `Delete` | Keep the panel open: let go of D-pad Left, see below |

Each time the menu opens the highlight is on the now-playing card, so a quick `X` always pauses.
`LT` from there walks into the chips above the cover (Devices, Repeat, Shuffle); `X` flips the one you
are on, or opens the devices.

**The panel kept open.** Walking a library with the triggers in one line is slow. Pull `LT` and `RT`
together while the menu is held open (keyboard: `Delete`) and let go of everything: the game's radio menu
closes and the panel stays. Then:

| Pad | Keyboard | Does |
| --- | --- | --- |
| D-pad | arrows | Move up, down, left, right (hold to keep moving). Above the first row is the row of kinds: left and right change the kind there |
| `A` | `Enter` | Open or play what is highlighted; on the now-playing card: pause |
| `B` | `Backspace` | Back; with nothing left to go back from: close the panel |
| hold `A` + D-pad left / right | `PageUp` `PageDown` | Previous / next track |
| hold `B` + D-pad up / down | `[` `]` | Volume |
| hold `A` on a song | | Add it to the queue |

The D-pad, `A` and `B` are kept from the game meanwhile; the triggers, the sticks and the other buttons
are not, so the car is driven on. The panel also closes when you tune away, leave the car or open the
pause menu, and by itself after a while without a press: Settings, "Stay open" (Off, 10 s, 20 s, 40 s,
Until closed). Tried in the game with the keyboard's keys; on a pad it waits for its first try.

With the menu closed the keyboard still works while the station is on: `P` pauses, `,` `.` move ten
seconds, and `End` tunes the car you sit in to the station without the menu. Every key can be changed in
`plugins\spotify_radio.ini`.

## What you need

- **GTA VI, Xbox Series build 1.0.2.1, running on PC.** The game is not part of this project and is
  not provided or linked here. The plugin checks the game's code when it starts and switches itself
  off on any other build.
- **Which runner.** Made on **VODKA**. Tried in the game on these, and only what the row says was
  seen there:

  | Runner | Seen in the game |
  |---|---|
  | **VODKA** | Everything on this page. |
  | **LarpCity** 1.3.1 | The station on the radio, the Spotify app's sound in the car, the panel under the radio menu, next track. Not tried there: the controller, your own library (the connected way), lyrics, frame generation. |
  | **Vice Mods VI** (vicemods6.com's app, which starts VODKA with its own VISE Menu) | The same four, with DLSS frame generation still running, and the app's volume given back when the game is closed. Not tried there: the controller, your own library, lyrics. |
  | **victory-bogdy** 2.5.0 | The same four, with DLSS frame generation still running (seen with the build before 0.3.0). Its engine loads its own ViceHook first, so the plugin's lines are in `mods\ViceHook.log`. Not tried there: the controller, your own library, lyrics. |
  | **larp-more-better** 0.8.1 | From 0.3.1: the same four, with the runner's spin fix on. Not tried there: the controller, lyrics, frame generation switched on (the runner starts with it off). |
  | **Tequila** 0.5.2 | From 0.3.1: the same four, with its spin fix on and its engine started directly. Not tried there: a start through its launcher, the controller, lyrics, frame generation switched on. |
  | **Clancy** 1.11.0 | The same four (seen with the build 0.3.1 is made from). Not tried there: its launcher, the controller, lyrics, frame generation switched on. |

  It talks to the game through VISE, and VISE also runs on CNF-Larp, DILIH, Jaxe, Sousa, LARPSLOP,
  ReVIctory, Vesper and VIctory, so it may well work there, but nobody has tried it: if you do, an
  [issue](https://github.com/MenfaMAN/gta-vi-spotify-radio/issues) saying how it went is welcome. On a runner other than
  VODKA use the zip, not the set-up program (it only knows VODKA's folder): the loader and the
  `plugins` folder go beside the runner's engine program: on LarpCity `Larp\bin` (beside
  `larp.exe`), on larp-more-better and Clancy the `bin` folder (beside `larp.exe`, `clancy.exe`),
  on Tequila the folder that has `tequila.exe`. Windows only (the sound is taken with a Windows API), so not VISE's Linux build.
- **[VISE](https://github.com/letilav0/VISE)**, the loader the plugin runs under (MIT): runner bundle
  0.9.5, whose core reports itself as 0.7.1.
- **The Spotify app for Windows**, for the way with nothing to set up (tried with the app from the
  Microsoft Store).
- For your library inside the game: **Spotify Premium**, Spotify's headless player **Soloist** and an
  API key for it from Spotify for Developers. The settings page in the game leads you to both.
- Windows. To build it yourself also [Rust](https://rustup.rs) and Python 3.11 or later; the
  [download](#install) needs neither.
- A pad is optional; the mod was built and tried with an Xbox Series pad.

Want a look first? Install with `--demo` (or set `demo = yes` in the settings file): the panel shows
the demo library of the pictures above and works without Spotify, Soloist or an account. Nothing is
played in it.

## Connect Spotify, once, in the game

Get in a car, hold the radio button and go to the Spotify
tile. With nothing connected yet the panel opens on **Settings**; its first two rows lead you
through it, one press at a time:
- **Spotify player.** The first press downloads Spotify's Soloist player and opens the folder to
  unpack it into. The next opens the key page: make your key there and copy it. Press again and the
  key is given to the player and taken off the clipboard. Then pick **GTA VI car radio** once in the
  Spotify app's device list; that pairs the car with your account.
- **Spotify library.** Spotify wants every listener to have a developer app of their own (one
  app serves five people at most). The first press opens a page in your browser with the two
  ways of making yours; choose there, then press the row again:
  - **Filled in for you.** Spotify's developer page opens and the form fills itself in (name,
    description, redirect address). You tick the box about Spotify's Developer Terms and press
    **Save**; that agreement is yours to make. The mod reads the new app's Client ID off the page
    by itself.
  - **By yourself.** On [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard):
    **Create app**, any name and description, redirect URI exactly `http://127.0.0.1:5588/login`
    (then **Add**), **Web API** if it asks which API, tick the terms box, **Save**. Copy the
    app's **Client ID** (never the client secret) and press the row again.

  Then a page opens with one button, **Continue to Spotify**: press it, then **Agree** on
  Spotify's page. (The button is there because Spotify's Agree fails with "Something went wrong"
  the first time its page is loaded in a tab; the button loads it twice for you. Should you see
  that error anyway, reload the page with F5 and press Agree again.) The form-filling works in Chrome, Edge, Brave and Opera (a small PowerShell script,
  `connect-app.ps1` beside the player, reads only pages of developer.spotify.com and never opens
  the client secret); it runs only if you choose it. It asks to read your playlists, saved shows and albums and
  what you played recently (for Home), and to see and start playback on your devices. No client secret is used, and the login is stored in one
  file on your PC.

The same by hand, if you prefer: `soloist\bin\soloist.exe setup-api-key --data-dir soloist\data`
and `target\release\spauth.exe login <client id> soloist\library.json`.

## Subtitles for a podcast

Spotify does not hand out what is said in an episode, so the lines are yours to bring: `.srt` files,
written by you, by the show, or by a speech-to-text tool from a recording you have. Keep a folder for
each show, named as the show is on Spotify, and in it a file for each episode, named by the episode's
number or by its title:

```
Subtitles/
  Ideas at Idle/
    012.srt                       "Episode #012 ..." , "Episode 12: ..." or "Ep. 12 ..."
    A Special - Live.srt          an episode without a number, by its title
```

Then name the outer folder in `local.json` (`"settings": {"subtitles_folder": "D:/Podcasts/Subtitles"}`)
or straight in the settings file, and reinstall. `speaker = ...` puts a name before each line and
`speaker_color` gives it one of the game's colours; `subtitle_delay` moves the lines earlier or later.
The **Subtitles** row of the settings page in the game switches them on and off, with or without the
lyrics of songs.

## Build it from the source

Instead of the download. With the game closed:

```
git clone https://github.com/MenfaMAN/gta-vi-spotify-radio
cd gta-vi-spotify-radio
python tools/setup.py --app "D:/Games/VODKA/app"
```

`--app` is the folder that has `vodka.exe`. The script does the four steps below and says `OK`,
`DO` or `MISSING` for each; run it again after putting right what was missing. Add `--demo` for a first
look without Spotify.

What it does, if you would rather do it by hand:

1. **Gets the loader.** `VISE-Runner-Bundle-0.9.5-windows-x64.zip` from VISE's releases, checked
   against the release's `SHA256SUMS.txt`, unpacked into `vise/`.

2. **Builds the plugin.** `cargo build --release` in `plugin/`.

3. **Notes where the game is.** `local.json` (see `local.example.json`) with `app` set to the folder
   that has `vodka.exe`. Lines under `settings` go into the plugin's settings file as they are.

4. **Installs.** `python tools/install.py install` copies the loader, the plugin and the two settings
   files beside `vodka.exe`, lists every file it placed with its hash, and keeps a copy of anything it
   replaced. `python tools/install.py status` shows them; `python tools/install.py uninstall` removes
   exactly those files.

Then [connect Spotify](#connect-spotify-once-in-the-game), once.

`vise.ini` is installed with `enable_overlay = false` and `frame_gen_compat = safe`. Keep it that way:
with the loader's overlay on, frame generation goes off.

## How it works

- **Radio.** The game layer (`plugin/src/larp`) adds a station to the game's own list and feeds it
  48 kHz stereo through the game's audio engine. It is forked from
  [ViceRadio](https://git.gtahub.st/EmberReD/viceradio).
- **Spotify audio.** The plugin runs Spotify's official player, Soloist, as a child process, turns its
  Windows audio session down to nothing, and takes that one process's output with WASAPI process
  loopback into the radio. Nothing is decrypted, saved or re-encoded by the plugin; control goes
  through Soloist's local WebSocket.
- **Library.** Spotify's Web API with a PKCE login of your own app, read on a worker thread; covers are
  kept on disk.
- **Settings.** The steps of connecting are plain data (`setup.rs`) carried out by `connect.rs`; what
  you set is in `prefs.rs` and kept in `plugins\spotify_radio\spotify-settings.txt`.
- **The panel.** Painted in memory (`paint.rs`, `screen.rs`) into one texture plus a small atlas, given
  to the game through VISE, and drawn each frame with the game's script sprite call. Highlight,
  progress bar and clock are separate small sprites, so moving costs no upload.
- **Subtitles.** Written to the game's own subtitle store on the script thread, timed by where Spotify
  says the episode is and by how much sound the game still holds.
- **The pad.** Read directly through XInput every frame; chords do not depend on which button lands
  first. The panel only shows while the game itself takes the button for its radio, so it stays away
  in a garage or a shop.

`target/release/uishot.exe demo <covers folder> <backdrop.png> <out folder>` renders the panel to PNG
files without the game, which is how the layout was worked on. `tools/mkdemolib.py` is how the demo
library was put together: the names are chosen there; the lengths, the episodes and the addresses of
the covers come from public catalogues and the shows' own feeds.

## Disclaimer

The short of [DISCLAIMER.md](DISCLAIMER.md), which is the one that counts:

- **Unofficial.** Not affiliated with, endorsed by or connected to Spotify, Rockstar Games, Take-Two
  Interactive, Microsoft, VODKA or VISE.
- **No warranty and no liability.** The mod is provided "as is". To the extent the law allows, its
  authors and contributors are not liable for any damage or loss from installing or using it: not for
  a Spotify key or account being revoked or closed, not for a game account, save or installation being
  banned or broken, not for anything else.
- **Your decision, your responsibility.** Using it may break Spotify's terms and the game's licence
  agreement. You use your own Spotify Premium account, your own developer key and your own copy of the
  game, and you answer for that. Whether it is allowed where you live is for you to find out; nothing
  here is legal advice.
- **Nothing of anyone else's is in the code.** No game files, no Spotify software or keys, no music,
  no cover files, and no way around copy protection. The screenshots above show the game and covers
  that belong to their owners, only to illustrate what the mod does; ask and they are taken out.

## Good to know

- **It is tied to one game build.** A game update means finding the game's internals again.
- **Spotify.** This is not a Spotify product. Spotify's developer terms do not allow moving its audio
  into another program or building a player like this one, so using it with your account is your own
  decision and your own risk; Spotify can revoke a key or act on an account. No copy protection is
  touched: the official player plays, on your Premium account.
- **Single player only.** Do not use it online.
- Soloist builds expire after about three months and need a fresh download; the library login lasts
  about half a year.
- Live audio from Spotify cannot be sped up or slowed down.
- Text shaping for scripts such as Arabic or Persian is not done yet: such titles may show with
  unjoined letters.

## Credits and licence

- [ViceRadio](https://git.gtahub.st/EmberReD/viceradio) by EmberReD: the radio game layer this is
  forked from (AGPL-3.0-only).
- [VISE](https://github.com/letilav0/VISE) by letilav0: the loader, its game UI bridge and its notes
  on the game (MIT).
- The station's tile is drawn by this project (`tools/mkart.py`). Put your own picture on it with
  `spotify_logo = ...` in the settings file.
- The songs, albums and shows named in the demo, and their covers in the pictures above, belong to
  their artists and makers. They are named and linked, not included: no music, artwork or episode is
  part of this project.

Copyright (C) 2026 mat.nikola and the authors of ViceRadio. Free software under the
[GNU Affero General Public License, version 3 only](LICENSE): use it, change it, share it, and share
your changes under the same licence.

Not affiliated with, endorsed by or connected to Rockstar Games, Take-Two Interactive, Spotify,
Microsoft or VODKA. All trademarks belong to their owners. No game files and no audio are distributed
with this project.
