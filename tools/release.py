"""Makes the download for people who do not build: a zip to unpack beside the runner's engine program, with the plugin built so
that no folder name of the PC it was built on is left in it.

  python tools/release.py [--wait]      --wait: starts once the game is closed (the build uses every core)

It builds into target/dist (apart from the usual build), looks through the built file for this PC's user
name and home folder, and writes dist/auxvi-<version>.zip with its SHA-256. Nothing is
uploaded.
"""
import hashlib, os, re, subprocess, sys, time, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
NAME = "spotify_radio"
REPO = "MenfaMAN/auxvi"

INSTALL = """AuxVI {version}
https://github.com/{repo}
Your Spotify library inside GTA VI's radio menu. (Up to 0.4.0 it was called "Spotify for GTA VI".)

Unofficial, and at your own risk: read DISCLAIMER.txt beside this file first. Installing means you accept it.

WHAT YOU NEED
  - GTA VI, Xbox Series build 1.0.2.1, running on PC. The plugin switches itself off on any
    other build.
  - The VISE loader already in the folder of the runner's engine program: runner bundle 0.9.5
    (https://github.com/letilav0/VISE/releases), unpacked as its own README says.
  - The Spotify app for Windows. For your library inside the game also Spotify Premium.

INSTALL
  1. Close the game.
  2. Unpack this zip into the folder of the runner's engine program (below), so that the plugin lies at
     plugins\\{name}.asi
  3. If you play with DLSS or FSR frame generation, have these two lines in vise.ini, under [vise]:
         enable_overlay = false
         frame_gen_compat = safe
     The mod draws through the game itself and needs no overlay.
  4. Open the Spotify app on this PC. Start the game, get in a car, hold the radio button and go to the
     Spotify tile: what the app plays comes out of the car radio (the app is turned down on your
     speakers for as long as you listen there).
     On foot, with the game's headphones or earbuds on, D-pad Left opens the same radio menu.
  5. For your playlists, albums and podcasts inside the game: go to Settings in the panel under the
     radio menu. Its first two rows lead you through connecting your account, one press at a time
     (Spotify's own player and a key for it, then a login for your library).

A first look without an account: start the game once, close it, set  demo = yes  in
plugins\\{name}.ini, and start it again.

WHICH FOLDER
  Beside the engine program, not the launcher: VODKA the app folder (vodka.exe), LarpCity Larp\\bin
  (larp.exe), larp-more-better and Clancy the bin folder (larp.exe, clancy.exe), Tequila its own folder
  (tequila.exe), victory-bogdy the folder of the version its launcher starts (victory-amd.exe).
  AuxVI-Setup.exe from the release page finds it by itself. The README says what was seen on each.

UPDATE     Unpack the new zip over the old one. Your settings are kept: the zip holds no settings file.
REMOVE     Delete plugins\\{name}.asi, plugins\\{name}.ini and the folder plugins\\{name}.

Single player only. Controls, subtitles for podcasts and everything else: the README at the address above.

The plugin is free software under the GNU Affero General Public License, version 3 only (LICENSE.txt).
Its source, as built for this file: https://github.com/{repo}/tree/{tag}
"""


def running():
    return "vodka.exe" in subprocess.run(["tasklist", "/FI", "IMAGENAME eq vodka.exe", "/NH"], capture_output=True, text=True).stdout


def personal(data):
    """Whether this PC's user name or home folder is in the bytes, as text or as Windows wide text."""
    home = Path.home()
    words = {home.name.lower(), os.environ.get("USERNAME", "").lower(), str(home).lower(), str(home).replace("\\", "/").lower()}
    words = [word.encode() for word in words if len(word) >= 3]
    # Where the project lives is named on purpose.
    data = data.lower().replace(REPO.lower().encode(), b"")
    return any(word in form for form in (data, data[::2], data[1::2]) for word in words)


def main():
    if NAME != "spotify_" + "radio" or not (HERE / "DISCLAIMER.md").is_file():
        sys.exit("only from the public copy of the project")
    if running():
        if "--wait" not in sys.argv:
            sys.exit("the game is running: close it, or pass --wait")
        print("waiting for the game to be closed", flush=True)
        while running():
            time.sleep(20)
        time.sleep(20)
    version = re.search(r'^version = "([^"]+)"', (HERE / "plugin" / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(1)
    tag = f"v{version}"
    home = Path.home()
    cargo_home = Path(os.environ.get("CARGO_HOME") or home / ".cargo")
    rustup_home = Path(os.environ.get("RUSTUP_HOME") or home / ".rustup")
    # The longest first: the build names source files in what it says when something goes wrong.
    remap = [(HERE, "."), (cargo_home, "cargo"), (rustup_home, "rustup"), (home, "home")]
    flags = [f"--remap-path-prefix={path}={to}" for path, to in remap]
    target = HERE / "target" / "dist"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    env.pop("RUSTFLAGS", None)
    built = subprocess.run(["cargo", "build", "--release", "--lib", "--locked"], cwd=HERE / "plugin", env=env)
    plugin = target / "release" / f"{NAME}.dll"
    if built.returncode != 0 or not plugin.is_file():
        sys.exit("the build failed: the lines above say why")
    data = plugin.read_bytes()
    if personal(data):
        sys.exit(f"{plugin} still holds this PC's user name or home folder: nothing was packed")
    files = {
        f"plugins/{NAME}.asi": data,
        f"plugins/{NAME}/LICENSE.txt": (HERE / "plugin" / "LICENSE").read_bytes(),
        f"plugins/{NAME}/DISCLAIMER.txt": (HERE / "DISCLAIMER.md").read_bytes(),
        f"plugins/{NAME}/INSTALL.txt": INSTALL.format(version=version, repo=REPO, name=NAME, tag=tag).replace("\n", "\r\n").encode(),
    }
    out = HERE / "dist" / f"auxvi-{version}.zip"
    out.parent.mkdir(exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as packed:
        for name, content in files.items():
            # A fixed time: the PC's clock and time zone stay out of it.
            packed.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), content, zipfile.ZIP_DEFLATED)
    print(f"{out}: {out.stat().st_size} bytes, {len(files)} files, for tag {tag}")
    print(f"sha256 {hashlib.sha256(out.read_bytes()).hexdigest()}  {out.name}")
    print(f"sha256 {hashlib.sha256(data).hexdigest()}  plugins/{NAME}.asi")


main()
