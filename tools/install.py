"""Installs or removes the Spotify station (and the VISE loader it runs under) in the VODKA folder.
Where that folder is is read from local.json (see local.example.json).

  python install.py status
  python install.py install [--test]     --test: also the Luau runtime and debug logging, for working on it
  python install.py uninstall [--purge]  --purge: also the settings file and what the plugin kept beside it

Nothing is touched while the game runs. Every file put in place is listed in installed.json with its hash;
uninstall removes exactly those. A file of the same name that was there before is copied to backup/ first.
"""
import hashlib, json, shutil, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from local import APP, HERE, SETTINGS

BUNDLE = HERE / "vise" / "VISE-Runner-Bundle-0.9.5-windows-x64"
PLUGIN = HERE / "target" / "release" / "spotify_radio.dll"
MANIFEST = HERE / "installed.json"
COLOR = next((arg.split("=")[1] for arg in sys.argv if arg.startswith("--color=")), "YELLOW")

VISE_INI = """[vise]
tick_hz = 60
game_tick = frame
log_level = info
enable_luau_watch = {luau}
# No DX12 hook at all: DLSS frame generation and frame pacing stay as VODKA runs them.
enable_overlay = false
frame_gen_compat = safe
check_updates = false
enable_save_blob = false
"""

PLUGIN_INI = """# The Spotify station on the car radio. Restart the game after a change. What you set on the
# Settings page in the game is kept apart from this file.
#
# Keys, working while the station is tuned in. A letter, a digit, or: Comma Period Minus Equals
# LeftBracket RightBracket Space Enter Home End Insert Delete PageUp PageDown Left Right Up Down F1..F12.
# Pause. With the radio menu open: take what is chosen.
play_pause = P
# Back and forward in what plays. With the radio menu open: move through the library.
back = Comma
forward = Period
seek_seconds = 10
# The previous and the next song or episode.
previous = PageUp
next = PageDown
volume_down = LeftBracket
volume_up = RightBracket
# With the radio menu open: back, and on the grid the next kind (Playlists, Podcasts, Albums, Settings).
panel = Home
# Tunes the radio of the car you sit in to the station, without the radio menu.
tune_in = End

# Decibels on top of the game's radio level, -40 to 10.
volume = 0

# Subtitles for podcast episodes, on the game's own subtitle line. They come from .srt files of
# yours: a folder for each show, named as the show, holding <episode number>.srt or
# <episode title>.srt. Name the folder that holds those folders here.
subtitles = yes
subtitles_folder =
# Later (more) or earlier (less, also below 0) subtitles, in milliseconds.
subtitle_delay = 60
# The name before each subtitle line, written as the game writes its speakers. Empty: none.
speaker =
# yes: always. no: only when the game's own Speaker Name setting is on.
speaker_always = yes
# Its colour, one of the game's: BLUE ORANGE RED GREEN YELLOW PURPLE PINK GOLD TEAL GREY.
speaker_color = {color}

# The station plays whatever the account plays, picked in the game (the panel under the radio
# menu) or in the Spotify app, where the car is a device. Spotify's own player, Soloist, runs
# beside the game for it; its sound goes to the radio only, not to the speakers.
spotify = yes
spotify_name = Spotify
# The folder with bin\\soloist.exe, data\\ (the API key and the pairing) and cache\\.
spotify_folder = {soloist}
# The name of the car in the Spotify app's device list.
spotify_device = GTA VI car radio
# Played when the account has nothing to carry on with: a Spotify URI.
spotify_start =
# Spotify's own volume of the car, 0 to 100.
spotify_volume = 100
# Decibels on top of the station, -20 to 10, until a boost is set on the Settings page.
spotify_gain = 3
# Whether other radios near you play the station too (your car when you step out of it, a car going by),
# as they do the game's own stations: yes or no.
other_radios = yes
# Your own picture for the tile on the radio menu (a square PNG or JPEG). Empty: the plugin's.
spotify_logo =

# yes: the demo's library with something of it made out to play, and no Spotify at all. For a
# look at the panel before an account is set up, and for screenshots.
demo = no
debug = {debug}
"""



def running():
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq vodka.exe", "/NH"], capture_output=True, text=True).stdout
    return "vodka.exe" in out


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def own_settings():
    """The lines of local.json's "settings" (and of --set key=value), which win over the ones above."""
    lines = dict(SETTINGS)
    lines.update(arg[6:].split("=", 1) for arg in sys.argv if arg.startswith("--set=") and "=" in arg[6:])
    return "".join(["\n# From local.json.\n"] + [f"{key} = {value}\n" for key, value in lines.items()]) if lines else ""


def plan(test):
    files = [(BUNDLE / name, APP / name) for name in ["xinput1_4.dll", "vise_core.dll", "ViceHook.dll", "profiles/1.0.2.1.json", "profiles/natives.1.0.2.1.json"]]
    files += [(BUNDLE / "licenses" / name, APP / "licenses" / f"VISE-{name}") for name in ["VISE.txt", "vicehook.txt"]]
    if test:
        files += [(BUNDLE / "plugins" / "vise-luau.asi", APP / "plugins" / "vise-luau.asi"), (BUNDLE / "licenses" / "Luau.txt", APP / "licenses" / "VISE-Luau.txt")]
    files += [(PLUGIN, APP / "plugins" / "spotify_radio.asi"), (HERE / "plugin" / "LICENSE", APP / "plugins" / "spotify_radio" / "LICENSE.txt")]
    vise_ini = VISE_INI.format(luau="true" if test else "false")
    if test:  # loopback-only debug bridge: run Luau in the game from a terminal while working on the plugin
        vise_ini += "\n[dev_bridge]\nenabled = true\nport = 19660\n"
    ini = PLUGIN_INI.format(debug="yes" if test else "no", color=COLOR, soloist=str(HERE / "soloist"))
    texts = [(vise_ini, APP / "vise.ini"), (ini + own_settings(), APP / "plugins" / "spotify_radio.ini")]
    return files, texts


def install(test):
    if running():
        sys.exit("vodka.exe is running: close the game first (nothing was changed)")
    if MANIFEST.exists():
        uninstall(False, quiet=True)
    files, texts = plan(test)
    missing = [str(src) for src, _ in files if not src.is_file()]
    if missing:
        sys.exit("missing: " + ", ".join(missing))
    backup = HERE / "backup" / time.strftime("%Y%m%d-%H%M%S")
    done = []

    def place(dst, write):
        if dst.exists():
            keep = backup / dst.relative_to(APP)
            keep.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(dst, keep)
            print("  was there, kept a copy:", keep)
        dst.parent.mkdir(parents=True, exist_ok=True)
        write(dst)
        done.append({"path": str(dst.relative_to(APP)).replace("\\", "/"), "sha256": digest(dst)})

    for src, dst in files:
        place(dst, lambda dst, src=src: shutil.copy2(src, dst))
    for text, dst in texts:
        place(dst, lambda dst, text=text: dst.write_text(text.replace("\n", "\r\n"), encoding="utf-8", newline=""))
    MANIFEST.write_text(json.dumps({"app": str(APP), "test": test, "at": time.strftime("%Y-%m-%d %H:%M:%S"), "files": done}, indent=1), encoding="utf-8")
    print(f"installed {len(done)} files into {APP}" + (" (test set)" if test else ""))


def uninstall(purge, quiet=False):
    if running():
        sys.exit("vodka.exe is running: close the game first (nothing was changed)")
    if not MANIFEST.exists():
        if not quiet:
            print("nothing installed")
        return
    listed = json.loads(MANIFEST.read_text(encoding="utf-8"))["files"]
    for entry in listed:
        path = APP / entry["path"]
        keep = path.name == "spotify_radio.ini" and not purge and not quiet
        if path.is_file() and not keep:
            path.unlink()
    if purge:
        shutil.rmtree(APP / "plugins" / "spotify_radio", ignore_errors=True)
        for log in ["vise.log", "ViceHook.log"]:
            (APP / log).unlink(missing_ok=True)
    for folder in [APP / "plugins" / "spotify_radio" / "logos", APP / "plugins" / "spotify_radio", APP / "plugins", APP / "profiles"]:
        try:
            folder.rmdir()
        except OSError:
            pass
    MANIFEST.unlink()
    if not quiet:
        print(f"removed {len(listed)} files" + ("" if purge else " (the settings and what the plugin kept are left)"))


def status():
    print("game running:", running())
    if not MANIFEST.exists():
        print("not installed")
        return
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    print(f"installed {data['at']}" + (" (test set)" if data.get("test") else ""))
    for entry in data["files"]:
        path = APP / entry["path"]
        state = "missing" if not path.is_file() else ("ok" if digest(path) == entry["sha256"] else "changed")
        print(f"  {state:8} {entry['path']}")
    print("plugin build is the installed one:", PLUGIN.is_file() and any(e["path"].endswith("spotify_radio.asi") and e["sha256"] == digest(PLUGIN) for e in data["files"]))


if __name__ == "__main__":
    command = sys.argv[1] if len(sys.argv) > 1 else "status"
    if command == "install":
        install("--test" in sys.argv)
    elif command == "uninstall":
        uninstall("--purge" in sys.argv)
    else:
        status()
