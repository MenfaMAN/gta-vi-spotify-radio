"""Builds AuxVI-Setup.exe with the mod inside.

  python installer/make.py --payload <the download zip, or a folder it was unpacked into> [--wait] [--jobs N] [--offline]

  --wait     starts once the game is closed (a build beside the running game is felt in it)
  --jobs N   how many parts are built at once
  --offline  builds from the crates already on this PC

The plugin and its three text files go into the program at build time: the build reads the folder
named by RADIO_PAYLOAD. The build leaves no folder name of this PC in the program, and this script
looks through the built file to make sure. It prints the file's size and SHA-256. Nothing is uploaded.
"""
import hashlib, os, subprocess, sys, time, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
NAMES = ["plugins/spotify_radio.asi", "plugins/spotify_radio/LICENSE.txt", "plugins/spotify_radio/DISCLAIMER.txt", "plugins/spotify_radio/INSTALL.txt"]
EXE = "AuxVI-Setup.exe"
# The programs the game runs in, as src/runners.rs has them.
ENGINES = ["vodka.exe", "larp.exe", "larp-znver5.exe", "clancy.exe", "tequila.exe", "victory-amd.exe"]


def running():
    there = subprocess.run(["tasklist", "/NH", "/FO", "CSV"], capture_output=True, text=True).stdout.lower()
    return any(f'"{name}"' in there for name in ENGINES)


def value(word):
    args = sys.argv[1:]
    return args[args.index(word) + 1] if word in args and args.index(word) + 1 < len(args) else None


def payload(target):
    """The folder with the mod's files: the one given, or the given zip unpacked into the build folder."""
    given = value("--payload")
    if not given:
        sys.exit("--payload is missing: name the download zip of the mod, or a folder it was unpacked into")
    given = Path(given).resolve()
    if given.is_file():
        folder = target / "setup-payload"
        with zipfile.ZipFile(given) as packed:
            for name in NAMES:
                (folder / name).parent.mkdir(parents=True, exist_ok=True)
                (folder / name).write_bytes(packed.read(name))
        given = folder
    missing = [name for name in NAMES if not (given / name).is_file()]
    if missing:
        sys.exit(f"{given} has no {', '.join(missing)}: it must look like the unpacked download zip")
    return given


def personal(data, allowed):
    """Whether this PC's user name or home folder is in the bytes, as text or as Windows wide text."""
    home = Path.home()
    words = {home.name.lower(), os.environ.get("USERNAME", "").lower(), str(home).lower(), str(home).replace("\\", "/").lower()}
    words = [word.encode() for word in words if len(word) >= 3]
    data = data.lower()
    # The address of the project's page, which INSTALL.txt names on purpose.
    for known in allowed:
        data = data.replace(known.lower().encode(), b"")
    return any(word in form for form in (data, data[::2], data[1::2]) for word in words)


def main():
    if "--help" in sys.argv or "-h" in sys.argv:
        sys.exit(__doc__)
    target = Path(os.environ.get("CARGO_TARGET_DIR") or HERE.parent / "target").resolve()
    files = payload(target)
    if running():
        if "--wait" not in sys.argv:
            sys.exit("the game is running: close it, or pass --wait")
        print("waiting for the game to be closed", flush=True)
        while running():
            time.sleep(20)
    home = Path.home()
    cargo_home = Path(os.environ.get("CARGO_HOME") or home / ".cargo")
    rustup_home = Path(os.environ.get("RUSTUP_HOME") or home / ".rustup")
    # The longest first: the program names source files in what it says when something goes wrong.
    remap = [(HERE, "."), (files, "payload"), (cargo_home, "cargo"), (rustup_home, "rustup"), (home, "home")]
    flags = [f"--remap-path-prefix={path}={to}" for path, to in remap]
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), RADIO_PAYLOAD=str(files), CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    env.pop("RUSTFLAGS", None)
    command = ["cargo", "build", "--release", "--locked"]
    if value("--jobs"):
        command += ["-j", value("--jobs")]
    if "--offline" in sys.argv:
        command.append("--offline")
    built = subprocess.run(command, cwd=HERE, env=env)
    exe = target / "release" / EXE
    if built.returncode != 0 or not exe.is_file():
        sys.exit("the build failed: the lines above say why")
    data = exe.read_bytes()
    page = (files / NAMES[3]).read_text(encoding="utf-8", errors="replace").splitlines()[1:2]
    if personal(data, [line.strip() for line in page if line.startswith("https://")]):
        sys.exit(f"{exe} still holds this PC's user name or home folder: do not pass it on")
    inside = subprocess.run([str(exe), "--version"], capture_output=True, text=True).stdout.strip()
    print(f"{exe}: {len(data)} bytes ({len(data) / 1048576:.2f} MB), of which the plugin is {(files / NAMES[0]).stat().st_size} bytes")
    print(inside)
    print(f"sha256 {hashlib.sha256(data).hexdigest()}  {EXE}")


main()
