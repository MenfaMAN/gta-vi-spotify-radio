# Memory: what the mod holds, measured

Branch `mem`. Measured on 23 December 2026 on one PC: Intel Core i9-14900K, 64 GB of RAM, GeForce RTX 5080
(the game's card), Windows 11 Pro build 26300; game build 1.0.2.1 under VODKA 0.9.1
(`VODKA-BUILD-ID:b97d1a94dc5a-20261223022120`), the loader's core logging `version=0.7.1`.
The owner's own set-up: account connected, Spotify's own player (`soloist.exe`) as the sound, `phone = yes`.

## How it is measured

From outside, the plugin's share of the game's 27 GB cannot be told apart. So the plugin counts itself
(`plugin/src/mem.rs`) and writes one line to `vise.log` at fixed moments:

`memory (<when>): heap <now> (peak <most>) in <n> pieces | textures <t> in <n> (most <m>) | covers <c> in <k> |
canvases <panel> panel, <phone> phone | fonts <f> | letters <l> in <n> | library <b> in <rows> rows | the rest <r>`

- **RAM: the heap, exact.** A Rust library brings its own allocator. Ours is the system's with a counter
  in front (`mem::Counting`, `#[global_allocator]`): every byte the plugin's own code asks for and gives
  back is counted, on whatever thread. `heap` is what is held at that moment, `peak` the most there
  ever was.
- **VRAM: the pixels handed to the game.** Every picture given to the game goes through one call
  (`larp/vise.rs` `picture`), which notes name, width and height: `textures` is width x height x 4 bytes
  summed over all of them, as they are handed over, and `most` the largest that sum ever was. Pictures
  that take turns behind one name (`name`, `name_2`, `name_3`) are each counted.
- **Where the heap is.** The large holders say what they hold: covers kept, the canvases the panel and
  the phone page are painted on, the fonts (measured while they are read), letters already drawn, the
  library's rows. `the rest` is the heap less those.
- **Beside the heap**, written as a line of its own: the plugin's file as it lies in the game's memory,
  the threads started by the plugin's code and how much stack they have touched.
- **The lines are written** when the plugin has loaded and 10 s later, at the first tune-in, before
  the panel is first shown, at every opening of the panel, 3 s into it, when it is put away, when its
  page is let go, when the phone app has been open 3 s, when it closes, when its page is let go, and
  once a minute if heap, textures or covers moved by more than 0.5 MB.
- **Without the game**: `target/release/memcheck.exe <covers folder> [nocuts]` walks the same pages with
  the demo library and prints the same line after each step. There no game takes the pictures: handing
  one over is only noted with its size, one picture a name.
- **In the game**: `python tools/memtest.py all` (launch, the states below with the keyboard's stand-ins,
  close, the owner's install back). `tools/gpumem.ps1` reads Windows' own counter of the game's video
  memory beside it.

## What is NOT in these figures

- Memory that Windows' own parts take when the plugin calls them (the TLS of its connections, the sound
  capture, the media session of the Spotify app, COM): that is the game process's own heap, not counted.
- The heap's own bookkeeping, some 16 bytes a piece: with 3000 to 9000 pieces, 0.05 to 0.15 MB (an
  estimate, not a measurement).
- What the game makes of a picture it is handed: its format on the card, copies the loader keeps. The
  plugin sees only what it hands over.
- Whether the game gives video memory back to Windows when a picture is replaced by a small one: see
  "The outside check" below. It did not show.
- The station's tile on the radio wheel: a 256 x 256 picture in the game's own compressed form (65,536
  bytes by the plugin's own arithmetic), loaded by the game from a file as its own stations' tiles are.
- The sound the game itself holds for the station, the loader, and everything beside the game: those
  are listed apart, below.

## In the game: the build that 0.4.0 is made from

Read again on 23 December 2026 at 21:30 to 21:55, after this branch was merged with the phone app drawn
inside the phone's own screen and the panel that stays open (`python tools/memtest.py all`, then
`memtest.py phone` three times). These are the figures of the README's table.

| State | RAM: the plugin's heap | Pixels handed to the game |
| --- | --- | --- |
| loaded, 10 s after loading | 4.03 MB | 0.14 MB |
| tuned in, panel never opened | 4.06 to 4.10 MB | 0.14 MB |
| panel shown for the first time, then open 3 s | 8.88 MB, then 10.61 MB | 4.76 MB (13.76 MB at the most) |
| panel open again 3 s | 12.15 MB | 13.76 MB at that moment, 4.76 MB after |
| after the walk (playlists, a playlist, podcasts, albums, a search), panel put away | 15.42 MB (peak 20.51 MB) | 4.76 MB |
| panel let go, 8 s later | 5.69 MB | 0.14 MB |
| panel opened again after that (painted in 6.9 ms, given in 1.3 ms) and let go again | 10.31 MB, then 5.69 MB | 4.76 MB, then 0.14 MB |
| phone app open 3 s (inside the phone's own screen) | 7.71 to 9.66 MB | 4.15 MB |
| phone put away, 8 s later | 5.31 to 5.48 MB | 0.14 MB |

- The first of these launches still left 4.15 MB of pixels with the game after the phone was put away:
  the two pictures the page is shown as inside the phone were not made small. Mended (`phone_rest.rs`)
  and read again in the three launches after it: 0.14 MB.
- Windows' counter of the game's video memory stood at 10,142 MB after each letting go, within 5 MB:
  as before, it does not show the game handing the memory back.
- Frame generation: `DLSS frame generation: running` in each launch.

## In the game: state by state (the two earlier launches of this branch)

Two runs, each one launch: run 1 at 19:46 (build `0cf47730`, before master's picture turn-taking was
merged: one picture a name, fonts in blocks of 128 letters), run 2 at 19:57 (build `25918030`: the build
of this branch but for its last cut, the small connection buffers). Frame generation: the runner's log
still says `DLSS frame generation: running ... presented_each=3` in both.

| State | RAM: the plugin's heap | Pixels handed to the game | Read in |
| --- | --- | --- | --- |
| (a) loaded, never tuned in (10 s after loading) | 4.49 MB | 0.14 MB: the phone's icon | run 2 |
| (b) tuned in, panel never opened | 4.55 MB | 0.14 MB | run 2 |
| (c) panel open on Home, 3 s | 11.03 MB | 4.76 MB; 13.76 MB for a moment while its covers came in | run 2 |
| (d) after Playlists, a playlist opened and walked, Podcasts, Albums, Settings, a search with 19 found | 18.69 MB | 4.76 MB; 13.76 MB while pages follow one another quickly | run 2 |
| (e) panel put away, 8 s later | 8.99 MB | 0.14 MB (the panel's four pictures: 256 bytes) | run 2 |
| (f) phone app open, 3 s | 8.12 MB | 2.54 MB | run 1 |
| (g) phone put away, 8 s later | 5.23 MB | 0.14 MB | run 1 |

- Most heap ever in a run: 19.62 MB (run 2).
- (c) in run 1: 10.63 MB and 4.76 MB; (e) in run 1 after a shorter walk: 5.19 to 6.01 MB and 0.14 MB.
- In (e) of run 2, 5.37 MB of the 8.99 MB is `the rest`, most of it buffers of connections left open
  after the covers and the search were fetched. The last cut makes those small: read without the game
  only (2.60 MB before, 0.79 MB after, on the demo walk with every cover fetched). **Not yet read in
  the game.**
- **Not read in the game with the final build**: the panel opened again after its page was let go, and
  (f) and (g). In run 2 the player was out of the car 11 s after (e) was read (`tuned out` at 17:59:30
  UTC, two seconds before the next key was sent; why is not known), so the panel did not open again
  and the phone step ran on foot, where its keys differ. These three were read in run 1, with one
  picture a name. `python tools/memtest.py all` reads them again in three and a half minutes.
- **Tequila** (the runner whose crash the turn-taking mends) was not run with this branch: to be run
  again by the runners' test.

Beside the heap (run 2): the plugin's file is 4.08 MB on the disk and 4.09 MB in memory once loaded; 12
threads of its own, with 0.19 MB of stack touched.

Beside the game (`tools/mem.py`, as Windows counts them, read while the panel was open):

| Program | Private | Working set | |
| --- | --- | --- | --- |
| `soloist.exe`, Spotify's own player (2 processes) | 30 MB (run 1), 31 MB (run 2) | 67 MB, 70 MB | an earlier day's reading, playing in a car: 41 MB and 80 MB |
| the guard (`rundll32.exe`) | not running in this set-up | | only without an own player; 2 MB on an earlier day |
| the Spotify app | not used in this set-up | | the listener's own app, about 890 MB on an earlier day |
| `vodka.exe`, the game itself | 26,885 MB, 27,687 MB | 11,790 MB, 13,099 MB | for scale |

## The panel's opening, in milliseconds

The base frame is 33.3 ms (30 a second). All on the game's script thread.

| | Painted | Handed to the game | Together | Read in |
| --- | --- | --- | --- | --- |
| First opening of a session | 13.0 ms, 9.1 ms | 2.6 ms, 2.3 ms | 15.6 ms, 11.4 ms | run 1, run 2 |
| Opened again after its page was let go (more than 8 s away) | 8.1 ms, 6.8 ms | 2.0 ms, 2.7 ms | 10.1 ms, 9.5 ms | run 1 (twice) |
| Opened again within 8 s (page kept) | 0.1 ms | 0.0 ms | 0.1 ms | run 2 |
| Before the cuts: opened again at any time | 0.0 ms | 0.0 ms | 0.0 ms | without the game |

- A picture of the page (1560 x 756) handed over: 56 times in run 2, 1.4 ms on average, 2.7 ms at most;
  33 times in run 1, 1.9 ms in the middle, 5.8 ms at most.
- So an opening after a rest costs what any move to another page costs (one painting, one hand-over),
  and stays under a third of a frame here. A picture taken 120 ms after the key (run 1) shows the whole
  panel with its covers: no frame with a stretched small picture.
- New since master's merge: `a new painting of spotify_radio_panel waits a moment: the game still draws
  from all 3 pictures of it` was written three times in run 2 (pages following one another faster than
  the 300 ms a picture must rest). That is the turn-taking's rule, not this branch's.

## Before and after the cuts

Before = the same build with `memory_cuts = no` in the settings file, which reads the fonts, keeps the
covers and holds the canvases as 0.3.0 does. Read **without the game** (`memcheck`, the demo library, covers from
the disk); the released 0.3.0 itself has no counter in it and was not read. The fonts, which are nearly
all of it, are read the same way in the game.

| State (without the game) | Heap before | Heap after | Pixels before | Pixels after |
| --- | --- | --- | --- | --- |
| (a) loaded | 77.86 MB | 2.85 MB | 0 | 0 |
| (c) panel open on Home | 79.39 MB | 9.00 MB | 4.62 MB | 4.62 MB |
| (d) after the walk | 83.90 MB | 13.51 MB | 4.62 MB | 4.62 MB |
| (e) panel put away, 8 s | 83.90 MB | 4.59 MB | 4.62 MB | 128 bytes |
| (f) phone app open | 84.45 MB | 7.55 MB | 7.02 MB | 2.40 MB |
| (g) phone put away, 8 s | 84.85 MB | 4.79 MB | 7.02 MB | 256 bytes |
| Most heap ever | 95.20 MB | 24.10 MB | | |

The cuts, with what each saves (without the game unless said):

1. **Fonts: 68.75 MB to 2.65 MB.** The drawing library worked out the shape of every letter of Segoe UI
   and Segoe UI Bold when it read them: 34.37 MB a pair, and the panel and the phone page each read a
   pair. Now one pair is shared, and a font is read with only the blocks of 256 letters asked for so
   far (plain and accented Latin, dashes and quotes from the start). The file is handed over with a
   shorter list of letters; the shapes are the same bytes, so what is drawn is the same
   (`a_font_read_in_part_draws_its_letters_just_as_the_whole_font_does`). Reading them at the start: 75 ms
   twice before, 7 ms once now. The price: the first word in another script reads the fonts again,
   once for that script: 9 ms for Cyrillic (fonts then 3.95 MB), 12 ms for Greek, 14 ms for Polish
   and Turkish letters. For letters the fonts do not have at all (Japanese, emoji) nothing is read.
2. **Canvases: 8.91 MB to 0 while nothing is shown.** The panel's page (1560 x 756, 4.50 MB), the
   phone's page and its test card (540 x 920, 1.90 MB each) and the two small atlases were made when the
   plugin started and kept. Now they are let go 8 s after the panel (or the phone) is put away, and
   had back by the next painting. The test card is only made when a test shows it.
3. **Pictures in the game: 4.76 MB (panel) and 2.40 MB (phone page) to 64 bytes each** while nothing of
   ours is drawn: there is no call to take a picture back, but one given again under its name replaces
   it, so 8 s after a page is put away each of its pictures is given again as 4 x 4 pixels (4 x 4 and
   not 1 x 1: the smallest block a compressed format knows). In the game the sum went from 4.76 MB to
   0.14 MB (run 1 and run 2). The 0.14 MB is the phone's icon (192 x 192), which the phone's own home screen draws
   whenever it is up; without `phone = yes` it is not there.
4. **Pictures that take turns (master's mend for the runner Tequila): 13.76 MB to 4.76 MB** whenever no
   page follows another within a second. Three pictures stand behind each name so that a new painting
   never replaces the one the game still draws from. As merged, all three stayed whole: three times the
   page. Now a picture left alone for 300 ms is taken again before a further one is made (a picture
   that is never painted anew while shown, as the atlases and the icon, stays one picture), a spare
   one left alone for 1 s is given again as 4 x 4, and a page put away makes all of its small. In the
   game (run 2): 4.76 MB with the panel standing, 13.76 MB as the most at one time (the three whole
   pictures, while covers come in or pages follow one another quickly), 256 bytes at rest. The rule
   that mends the crash is unchanged: nothing is given into a picture drawn from in the last 300 ms.
5. **Covers: no bound to 8 MB at most**, least recently asked for first, and never one that the page on
   the screen asked for; at rest only the covers of the pages as they were last painted stay (5.67 MB
   to 1.37 MB on the demo walk; 5.78 MB to 0.71 MB in run 2), so a page opened again has its covers in
   its first painting. Before, up to 900 covers were kept whatever their size (a grid's cover is 0.16
   MB). Covers were already kept no larger than drawn.
6. **Connections left open: 2.60 MB to 0.79 MB** after the walk with every cover fetched. Each open
   connection held half a megabyte of buffers for good; now one is kept a fetcher, with small buffers.

## The outside check, tried once

`tools/gpumem.ps1` read Windows' counter `GPU Process Memory \ Dedicated Usage` for the game every 1.7 s
through run 2. Standing still, the counter moves by about 0.3 MB between readings.

- When the panel's page was let go (17:59:19 UTC, 4.62 MB of pixels replaced by 256 bytes): 10,393.3 MB
  before, 10,393.2, 10,393.1, 10,393.0, 10,393.3 MB in the six seconds after. **No drop above the noise.**
- Steps up of about one page do show (10,387.1 to 10,391.8 MB as the search's page came, 17:59:09).
- So the ledger is what can be said: the plugin holds a few hundred bytes of pictures in the game while
  its panel is away. That the game hands the freed video memory back to Windows was **not** seen in the
  ten seconds watched; it may keep it for its own next textures. Nothing here is built on this check.

## Tests

`cargo test --release --lib`: 141 passed (119 before; 7 came with master's merge, 15 are new here). New here: the counter
counts up and down and remembers its peak; the ledger sums pictures, counts one given again once, knows
the numbered ones behind a name; the covers stay under their bound over sixty pages and the page on the
screen keeps all of its own; a page larger than the bound still has all its covers; at rest the panel's
and the phone's last pages keep theirs; a panel (and a phone page) let go holds no canvas and is painted
again just as it was; a font read in part draws its letters as the whole font does; letters of a kind
not read yet are read when first drawn; spare pictures are made small and the one drawn from never is.
