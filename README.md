# AuxVI: Spotify in GTA VI's radio menu (GTA 6 PC mod)

[![Latest release](https://img.shields.io/github/v/release/MenfaMAN/auxvi?label=release&color=ff6eb4)](https://github.com/MenfaMAN/auxvi/releases/latest)
[![Licence: AGPL-3.0-only](https://img.shields.io/badge/licence-AGPL--3.0--only-555)](LICENSE)

**Your whole Spotify library, inside GTA VI's (GTA 6) own radio menu. Browse covers, search, pick a song
and keep driving. A free, open-source mod for the PC version.**

**[Website](https://menfaman.github.io/auxvi/)** · **[Download](https://github.com/MenfaMAN/auxvi/releases/latest)** · [Install](#install) · [What you get](#what-you-get) · [Controls](#controls)

**[Watch the film (1:04)](https://youtu.be/lCdJ6ocgB2Q)** · [Short](https://youtube.com/shorts/iV1wqjd-Dho) · [Saving a song from the radio (12 s)](https://youtube.com/shorts/YO6rfU5Qx7M)

[![Watch the film: Spotify in GTA VI, in the car and on the in-game phone](docs/media/film.jpg)](https://youtu.be/lCdJ6ocgB2Q)

Most Spotify mods add a station that plays whatever the desktop app is playing: to change the playlist you
leave the game. **AuxVI puts the library itself in the radio menu.** Hold D-pad Left on the Spotify station
and your playlists, albums, podcasts and search open right under the radio bar.

![AuxVI: your Spotify library with covers, under GTA VI's radio menu](docs/media/home.jpg)

- **Browse while you drive.** Home, Search, Playlists, Podcasts and Albums as covers. Hold D-pad Left, move
  with the right stick, `A` plays. The triggers stay the car's.
- **It follows you out of the car.** On foot the same menu works through the game's own headphones. There is a
  Spotify app for the in-game phone too: press play there and your character puts their headphones on. The phone
  app is off as it comes; `phone = yes` in `plugins/spotify_radio.ini` switches it on.
- **Catch that song.** A good song on the game's own radio? Press `X` in the radio menu and it is in your Spotify
  Liked Songs. New in 0.7.0.
- **Queue from your phone.** Add a song in the Spotify app on your phone and it plays next in the car.
- **Podcasts too.** Your shows, their episodes and how far you got.
- **Not on Spotify?** Set **Music from** to YouTube Music in the panel's Settings: the station plays its window. New in 0.8.0.
- **Lyrics on the game's own subtitle line**, in time with the song, in italics and light yellow so they never pass
  for dialogue. Off until you switch them on.
- **Real radio sound.** It plays through the game's radio, so it sounds like it comes from the car. No overlay:
  DLSS frame generation stays on.

![Walking the Spotify library with the pad in GTA VI](docs/media/demo.gif)

![Saving a song of GTA VI's own radio to Spotify's Liked Songs](docs/media/catch.gif)

Works with LarpCity, larp-more-better, Clancy, Tequila, victory-bogdy and VODKA: [what was seen on each](#what-you-need).

*AuxVI was called "Spotify for GTA VI" up to 0.4.0. Same mod, same files: install over the old one and your
settings and login stay.*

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

**Or YouTube Music instead of Spotify.** Set **Music from** to YouTube Music on the Settings page. The panel
then opens YouTube Music's own page in a browser window on the PC, and what you play there comes out of
the car radio. There is no library in the game for it: [what it does and does not do](#youtube-music).

## Install

**With the set-up program.** Take `AuxVI-Setup.exe` from
[Releases](https://github.com/MenfaMAN/auxvi/releases/latest) and run it with the game closed. It finds the
program you start the game with (VODKA, LarpCity, larp-more-better, Clancy, Tequila, victory-bogdy), or you
show it the folder. It says what is there and what is missing, fetches the VISE loader if you have none, and
installs, updates or removes the mod. One small window, no admin rights.
Windows will warn that it does not know the publisher: the program is not signed (a certificate costs
money this project does not have). Its source is in [`installer/`](installer); if you would rather
not run it, use the zip.

![The set-up program](installer/pictures/fresh.png)

**With the zip.** With the game closed:

1. **Have the VISE loader** in the folder of the runner's engine program ([which folder](#what-you-need)):
   [runner bundle 0.9.5](https://github.com/letilav0/VISE/releases/tag/v0.9.5) (see
   [What you need](#what-you-need)).
2. **Unpack the zip.** Take `auxvi-<version>.zip` from
   [Releases](https://github.com/MenfaMAN/auxvi/releases/latest) and unpack it into that same folder. An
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
Install the "AuxVI" mod from https://github.com/MenfaMAN/auxvi on this PC: read AGENTS.md there
and follow "Install from the release" for my game folder "<the folder of my runner's engine program>", with the game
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
- **Search.** Next to Home in the same panel: a QWERTY keyboard for the right stick, and
  what Spotify finds under them as covers (songs, albums, playlists, podcasts), to play or open.
- **Shuffle, repeat, the queue and your devices.** Three chips above the cover flip shuffle and repeat
  and open the devices of your account, to move the music to another one and back to the car. What
  comes next is shown under what is playing, and a held `A` on a song adds it to the queue.
- **Catch that song.** A good song on one of the game's own stations? Keep D-pad Left held and press `X`
  (`/` on the keyboard, at any time): it goes into your Liked Songs on Spotify, and the subtitle line says
  which one was saved. Tried at the wheel; it is also made for other seats and for headphones, not tried there yet.
  The game names the song
  and its artist, and only a sure match is saved: the same title by the same artist, the plain studio version
  before any other. Without one nothing is saved and it says so, as it does during adverts and talk, and
  for a song you already have. It needs your library connected (below); a login made before this version
  is asked for once more, only when you want this.
- **YouTube Music, if you prefer it.** In the panel's Settings, set **Music from** to YouTube Music. Its first row
  opens a YouTube Music window (Microsoft Edge or Chrome); what plays there comes out of the car radio, with its
  cover, pause and next, and not out of your speakers. You pick the music in that window: YouTube Music gives other
  programs no library to browse. Its adverts play as they do in the browser. Tried in the game under VODKA, with Edge
  and without an account; not tried signed in.
- **Music on a bicycle.** Press play on a ride with no radio and your character puts on the headphones they own.
  Seen on a BMX.
- **"Is it working?"** A chip in Settings opens one page with a green, red or grey line for each part (game version,
  loader, player, library, headphones, sound) and what to do about a red one.
- **Your phone's queue plays in the car.** Add a song to the queue in the Spotify app on your phone, and it
  plays next in the game: [how](#add-songs-from-your-phone).
- **A Spotify app on the game's phone (off as it comes).** A tile on the phone's home screen opens
  the app inside the phone's own screen, in the car and on foot: the game itself draws the page on
  the glass, lit and slanted as the phone is held and behind the thumb. It is laid out as a music
  app on a phone is: a bar at the foot with Home, Search and Your Library, a small bar of what
  plays that opens its own page (cover, progress, shuffle, previous, pause, next, repeat, the
  devices of your account, what comes next), a keyboard on the glass for Search. The D-pad moves,
  A takes, B goes back level by level and out to the home screen.
  While the app is open the home screen's tiles, its Reminders box and the name
  under the tiles are taken away, and the game's list of prompts says SELECT and BACK, as it does
  in the phone's own apps, in place of the home screen's three; all of it is put back when you
  leave. Play is heard on what you listen with: the radio of the car you sit in, or on foot your
  headphones, which it puts on for you when you own a pair; with neither it tells you to buy some first. The tile is added through VISE: no
  changed runner. Switch it on with
  `phone = yes` in `plugins\spotify_radio.ini`. Known: the phone's line of time and weather stays
  at the top of the glass, as a phone's status bar does (the game draws it itself and nothing was
  found that takes it away); raised while one of the game's own notices is up (seen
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
  how much of the game shows through the panel, its colour, and how long it stays without a press.
  What you set is kept between sessions.
- **Made for the pad.** Hold D-pad Left, and the right stick moves, `A` picks, `B` goes back. The triggers stay the
  car's. Let go of the radio button and the panel is gone. Keyboard keys exist for all of it.
- **Light.** With Spotify no browser is run beside the game (YouTube Music is a browser window: see
  [its cost](#youtube-music)). Inside the game the plugin holds 3 to 4 MB of memory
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
| ![Your Spotify playlists as covers in the GTA VI radio menu](docs/media/covers.jpg) | ![A Spotify playlist opened in GTA VI](docs/media/playlist.jpg) |
| Your playlists as covers | A playlist, opened |
| ![Lucia with earbuds in, a line of the song on the subtitle line](docs/media/headphones.jpg) | ![The Spotify app on the phone in GTA VI](docs/media/phone.jpg) |
| On foot, through the game's headphones | The phone app (off as it comes) |

![The lyrics of the song that plays, on the game's own subtitle line](docs/media/lyrics.jpg)

![Podcast subtitles on the game's own subtitle line](docs/media/subtitles.jpg)

## YouTube Music

On the Settings page, set **Music from** to **YouTube Music**. The station is then called YouTube Music, and
the panel has two pages: Home, which shows what plays, and Settings.

1. In the panel press `X` (keyboard: `P`). YouTube Music opens on the PC in a browser window of its own.
2. Sign in there, or do not, and play something.
3. Go back to the game. The music comes out of the car radio, and the window is silent on your speakers
   while you listen. Tune away or leave the car and it is paused and gets its volume back.

What works: title, artist and cover, how far the song is, pause, next and previous.

What to know first:

- **No library in the game.** YouTube Music gives other programs none. You pick songs and playlists in its
  window. Shuffle, repeat and the queue are there too.
- **Closed during a song it asks first.** YouTube Music's page asks whether to leave it, and plays on until you
  answer. If you are not listening in the game just then, the window stays silent on your speakers until you
  have answered.
- **Ads stay.** The mod does not touch them. When YouTube Music plays an ad, it plays in the car too. (None
  came up in the tests.)
- **Its terms.** Moving the sound into a game may strain YouTube's terms of service. The account is yours,
  and so is that decision. Nothing is downloaded or saved, and no YouTube API is used.
- **It is a browser window, so it is not light.** Measured once, minimised and playing: 569 MB of private
  memory in 11 processes, and about 4 % of one processor core. Its profile folder took 471 MB on the disk.
- **The cover is small.** The browser hands over 120 to 150 pixels, so it looks soft in the panel.
- **Previous** started the running song over in every test. Going back to the song before was not seen.
- **Pause before you close the window.** Asked to close during a song it stayed open, did not take the mod's
  pause, and the music went on aloud on the speakers.
- **Start it with the window in view.** A page that was opened minimised did not begin to play until the
  window had been shown once. After that it plays on minimised, and goes on to the next song.

The window uses Microsoft Edge, or Google Chrome when there is no Edge, with a profile folder of its own
(`plugins\spotify_radio\ytmusic`). So your other tabs are not taken along: a tone played in a second Edge
window stayed on the speakers and was not in the radio's sound. The mod never sees your login. It never
closes the window: close it yourself when you are done. To sign out for good, delete that folder.

**Not tried in the game yet.** All of this was run with a check program that asks for the sound as the
game does (`ytmcheck.exe`), signed out, on one PC with Edge and Chrome 159. Not tried at all: a signed-in
account, lyrics and the volume keys with this source.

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

The same with headphones or earbuds on, on foot: the game sells them at its Electronics shops, and with them
on D-pad Left opens its radio menu there too.

1. **Hold D-pad Left** on the Spotify station, and keep it held. The radio menu opens with your library
   under it, the world slowed behind them. Let go and all of it is gone.
2. **Push the right stick down**, into the panel (on a keyboard: the Down arrow; there you can let go of Left). You are on the row Home, Search, Playlists, Podcasts, Albums, Settings:
   left and right change it, Down goes into it.
3. **`A` picks, `B` goes back** one step, and from the top row out of the panel.

| Pad | Keyboard | Does |
| --- | --- | --- |
| *With the radio menu held open* | | |
| right stick down | Down arrow | Go into the panel |
| `X` | `P` | Pause and play |
| `Y` | `PageDown` | Next track |
| `X`, on one of the game's own stations | `/` (menu open or not) | Save the song that plays to your Liked Songs |
| *In the panel, Left still held* | | |
| right stick | arrows | Move (keep it pushed to keep moving) |
| `A` | `Enter` | Open or play what is highlighted |
| `B` | `Backspace` | One step back; on the top row: back to the radio menu (keyboard: close) |
| let go of D-pad left | hold `Backspace` | Close from anywhere |
| hold `A` + right stick left / right | `PageUp` `PageDown` | Previous / next track |
| hold `B` + right stick up / down | `[` `]` | Volume |
| hold `A` on a song | hold `Enter` | Add it to the queue |
| hold `B` | hold Left arrow | Back to the game's radio menu |

`Home` on the keyboard opens and closes the panel without the radio menu.

While you are in the panel the game's radio menu stays open, with the world slowed behind it, until you leave
the panel. The D-pad, the right stick, `A`, `B`, `X` and `Y` are kept from the game meanwhile; the triggers
and the left stick are not. Opened with a keyboard, the panel goes by itself a moment after you picked
something to play, after 10 seconds without a press (Settings, "Closes by itself": 5 s, 10 s, 20 s, Until closed), and when
you tune away, leave the car or open the pause menu.

With the menu closed the keyboard still works while the station is on: `P` pauses, `,` `.` move ten
seconds, and `End` tunes the car you sit in to the station without the menu. Every key can be changed in
`plugins\spotify_radio.ini`.

## Add songs from your phone

The station plays what your Spotify account plays, so the Spotify app on your phone is a remote control for it:

1. In the game, tune in to the Spotify station.
2. On the phone, logged in to the same account, open Spotify and tap the devices icon. Choose **GTA VI car
   radio**, if it is not the one playing already.
3. Find a song and choose **Add to queue**, as usual. It plays after the current one, before the rest of the
   playlist.

With the library connected, or with Spotify's own player set up, a line in the game says what was added, and
that it is next when it is. With your library connected the queue also shows under what is playing.

With nothing set up, where the station plays the Spotify app on your PC, choose your PC on the phone instead of
**GTA VI car radio**. The rest is the same; the line in the game then needs the library connected, and can
take up to a quarter of a minute.

## What you need

- **GTA VI, Xbox Series build 1.0.2.1, running on PC.** The game is not part of this project and is
  not provided or linked here. The plugin checks the game's code when it starts and switches itself
  off on any other build.
- **Which runner.** AuxVI is not tied to one: it runs under the VISE loader. Tried in the game on
  these, and only what the row says was seen there. None of them is part of this project or linked
  here; take care with copies under a known name from places you do not know.

  | Runner | Seen in the game |
  |---|---|
  | **VODKA** | Everything on this page (catching a song: at the wheel; YouTube Music: with Edge, not signed in); AuxVI is made on it. Its developer ended VODKA on 24 December 2026. AuxVI needs nothing from its servers and still supports a copy you already have. |
  | **LarpCity** 1.3.1 | The station on the radio, the Spotify app's sound in the car, the panel under the radio menu, next track. Not tried there: the controller, your own library (the connected way), lyrics, frame generation. |
  | **Vice Mods VI** (vicemods6.com's app, which starts VODKA with its own VISE Menu) | The same four, with DLSS frame generation still running, and the app's volume given back when the game is closed. Not tried there: the controller, your own library, lyrics. |
  | **victory-bogdy** 2.5.0 | The same four, with DLSS frame generation still running (seen with the build before 0.3.0). Its engine loads its own ViceHook first, so the plugin's lines are in `mods\ViceHook.log`. Not tried there: the controller, your own library, lyrics. |
  | **larp-more-better** 0.8.1 | 0.7.0 with VISE 0.9.10, put in by the set-up program: your own library in the panel, its sound in the car, next track, a song added to the queue from outside the game, and catching a song from the game's radio. The station's name line under its tile stays empty there. Not tried: the controller, lyrics, frame generation switched on (the runner starts with it off). |
  | **Tequila** 0.5.2 | From 0.3.1: the same four, with its spin fix on and its engine started directly. Not tried there: a start through its launcher, the controller, lyrics, frame generation switched on. |
  | **Clancy** 1.11.0 | The same four (seen with the build 0.3.1 is made from). Not tried there: its launcher, the controller, lyrics, frame generation switched on. |

  It talks to the game through VISE, and VISE also runs on CNF-Larp, DILIH, Jaxe, Sousa, LARPSLOP,
  ReVIctory, Vesper and VIctory, so it may well work there, but nobody has tried it: if you do, an
  [issue](https://github.com/MenfaMAN/auxvi/issues) saying how it went is welcome. The loader and the
  `plugins` folder go beside the runner's **engine program**, not its launcher: on VODKA the `app` folder
  (`vodka.exe`), on LarpCity `Larp\bin` (`larp.exe`), on larp-more-better and Clancy the `bin` folder
  (`larp.exe`, `clancy.exe`), on Tequila its own folder (`tequila.exe`), on victory-bogdy the folder of the
  version its launcher starts (`victory-amd.exe`). The set-up program finds it by itself. Windows only (the sound is taken with a Windows API), so not VISE's Linux build.
- **[VISE](https://github.com/letilav0/VISE)**, the loader the plugin runs under (MIT): runner bundle
  0.9.5, whose core reports itself as 0.7.1. 0.9.10 was tried too, on larp-more-better.
- **The Spotify app for Windows**, for the way with nothing to set up (tried with the app from the
  Microsoft Store).
- For YouTube Music: Microsoft Edge (part of Windows) or Google Chrome. An account is not needed.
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
  what you played recently (for Home), to see and start playback on your devices, and to change your library:
  that one is only used to save a song when you press the button for it. No client secret is used, and the login is stored in one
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
git clone https://github.com/MenfaMAN/auxvi
cd auxvi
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
  ViceRadio.
- **Spotify audio.** The plugin runs Spotify's official player, Soloist, as a child process, turns its
  Windows audio session down to nothing, and takes that one process's output with WASAPI process
  loopback into the radio. Nothing is decrypted, saved or re-encoded by the plugin; control goes
  through Soloist's local WebSocket.
- **YouTube Music.** `ytmusic.rs` opens the page as a browser window with a profile folder of its own, which
  makes it a set of processes of its own. Those are found by that folder, and their sound is taken in the
  same way (`desktop.rs`). What plays and the buttons go over Windows' media controls. Windows keeps one
  volume for a program, so a window of your own browser that began to play meanwhile would come up as quiet
  as the one turned down; `kept.rs` puts that kept volume back (in your user's part of the registry, and only
  where it is as low as the mod sets it).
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
  first. When the panel shows and what each press does is one state machine without the game in it
  (`stay.rs`); its tests replay a drive press by press.

`target/release/uishot.exe demo <covers folder> <backdrop.png> <out folder>` renders the panel to PNG
files without the game, which is how the layout was worked on. `tools/mkdemolib.py` is how the demo
library was put together: the names are chosen there; the lengths, the episodes and the addresses of
the covers come from public catalogues and the shows' own feeds.

## Disclaimer

The short of [DISCLAIMER.md](DISCLAIMER.md), which is the one that counts:

- **Unofficial.** Not affiliated with, endorsed by or connected to Spotify, Google, YouTube, Rockstar Games, Take-Two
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

- **Too quiet?** Get 0.8.1 or later. It is louder as it comes, and the volume slider in the Spotify app no longer
  matters: the plugin notices how far it is down and makes up for it, within about ten seconds the first time and from
  the first sound after that. Below 20% it stays quieter, and at 0 nothing comes. For more, raise **Volume boost** in the panel's Settings, up to +9 dB.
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

- ViceRadio by EmberReD: the radio game layer this is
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
