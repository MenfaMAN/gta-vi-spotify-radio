"""Sets the mod up from a fresh copy of the project, start to finish: gets the loader (checked against its
known hash), builds the plugin, notes where the game is, and installs. Safe to run again.

  python tools/setup.py --app "D:/Games/VODKA/app"     the folder that has vodka.exe
  python tools/setup.py --app "..." --demo              with the demo library on, for a first look without Spotify
  python tools/setup.py --check [--app "..."]           only says what is there and what is missing

Every line it prints starts with OK, DO, MISSING or NOTE (the disclaimer, see DISCLAIMER.md); it ends with
exit code 0 only when the mod is installed.
Nothing is installed while the game runs. Connecting Spotify is done afterwards in the game, by the person
whose account it is: this script never asks for an account, a password or a key.
"""
import hashlib, json, os, shutil, subprocess, sys, urllib.request, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
BUNDLE = "VISE-Runner-Bundle-0.9.5-windows-x64"
BUNDLE_URL = f"https://github.com/letilav0/VISE/releases/download/v0.9.5/{BUNDLE}.zip"
# Of the release's own SHA256SUMS.txt: anything else is not unpacked.
BUNDLE_SHA256 = "d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e"
PLUGIN = HERE / "target" / "release" / "spotify_radio.dll"


NOTICE = """NOTE: Spotify for GTA VI is an unofficial mod with no warranty. It is not made or approved by Spotify,
NOTE: Rockstar Games or Take-Two, and its authors are not liable for anything that comes of using it.
NOTE: Using it may break Spotify's terms and the game's licence agreement; what happens to your Spotify
NOTE: account and your copy of the game is your own responsibility. Read DISCLAIMER.md: going on with
NOTE: the install means you accept it."""


def say(kind, text):
    print(f"{kind}: {text}", flush=True)


def running():
    return "vodka.exe" in subprocess.run(["tasklist", "/FI", "IMAGENAME eq vodka.exe", "/NH"], capture_output=True, text=True).stdout


def loader(check):
    folder = HERE / "vise" / BUNDLE
    if (folder / "vise_core.dll").is_file():
        say("OK", f"the VISE loader is in {folder}")
        return True
    if check:
        say("MISSING", f"the VISE loader ({BUNDLE_URL})")
        return False
    packed = HERE / "vise" / f"{BUNDLE}.zip"
    packed.parent.mkdir(parents=True, exist_ok=True)
    if not packed.is_file():
        say("DO", f"downloading {BUNDLE_URL}")
        with urllib.request.urlopen(urllib.request.Request(BUNDLE_URL, headers={"User-Agent": "setup"}), timeout=120) as answer, open(packed, "wb") as out:
            shutil.copyfileobj(answer, out)
    found = hashlib.sha256(packed.read_bytes()).hexdigest()
    if found != BUNDLE_SHA256:
        packed.unlink()
        say("MISSING", f"the download's hash is {found}, not the release's {BUNDLE_SHA256}: it was deleted, nothing was unpacked")
        return False
    with zipfile.ZipFile(packed) as bundle:
        bundle.extractall(HERE / "vise")
    say("OK", f"the VISE loader, hash checked, unpacked into {folder}")
    return (folder / "vise_core.dll").is_file()


def build(check):
    if not (HERE / "plugin" / "Cargo.toml").is_file():
        say("MISSING", f"the plugin's source in {HERE / 'plugin'}: run this from a full copy of the project")
        return False
    if shutil.which("cargo") is None:
        say("MISSING", "Rust (cargo): install it from https://rustup.rs, open a new terminal, and run this again")
        return False
    if check:
        say("OK" if PLUGIN.is_file() else "MISSING", f"the built plugin, {PLUGIN}")
        return PLUGIN.is_file()
    say("DO", "building the plugin (a few minutes the first time)")
    # Into this project's own target folder, wherever the PC's cargo usually builds.
    done = subprocess.run(["cargo", "build", "--release"], cwd=HERE / "plugin", env=dict(os.environ, CARGO_TARGET_DIR=str(HERE / "target")))
    if done.returncode != 0 or not PLUGIN.is_file():
        say("MISSING", "the build failed: the lines above say why")
        return False
    say("OK", f"built {PLUGIN}")
    return True


def place(app, demo, check):
    local = HERE / "local.json"
    known = json.loads(local.read_text(encoding="utf-8")) if local.is_file() else {}
    app = Path(app) if app else Path(known["app"]) if known.get("app") else None
    if app is None:
        say("MISSING", 'where the game is: pass --app "<the folder that has vodka.exe>"')
        return False
    if not (app / "vodka.exe").is_file():
        say("MISSING", f"vodka.exe in {app}: --app must be the folder that has it")
        return False
    say("OK", f"the game's folder is {app}")
    if check:
        return True
    known["app"] = str(app).replace("\\", "/")
    settings = known.setdefault("settings", {})
    if demo:
        settings["demo"] = "yes"
    else:
        settings.pop("demo", None)
    local.write_text(json.dumps(known, indent=1) + "\n", encoding="utf-8", newline="\n")
    return True


def main():
    args = sys.argv[1:]
    check, demo = "--check" in args, "--demo" in args
    app = args[args.index("--app") + 1] if "--app" in args and args.index("--app") + 1 < len(args) else None
    if sys.platform != "win32" or sys.version_info < (3, 11):
        say("MISSING", "Windows and Python 3.11 or later")
        sys.exit(2)
    print(NOTICE, flush=True)
    ready = [loader(check), build(check), place(app, demo, check)]
    if not all(ready):
        sys.exit(2)
    tools = HERE / "tools"
    if check:
        status = subprocess.run([sys.executable, str(tools / "install.py"), "status"], capture_output=True, text=True).stdout
        installed = "plugin build is the installed one: True" in status
        say("OK" if installed else "MISSING", "the mod is installed and is this build" if installed else "the mod is not installed, or an older build is: run this without --check")
        sys.exit(0 if installed else 2)
    if running():
        say("MISSING", "the game is running: close it and run this again (nothing was installed)")
        sys.exit(2)
    if subprocess.run([sys.executable, str(tools / "install.py"), "install"]).returncode != 0:
        say("MISSING", "the install failed: the lines above say why")
        sys.exit(2)
    subprocess.run([sys.executable, str(tools / "install.py"), "status"])
    say("OK", "installed" + (" with the demo library on (no Spotify is used; run again without --demo for the real thing)" if demo else ""))
    say("DO", "start the game, get in a car, hold the radio button and go to the Spotify tile: its Settings page leads through connecting the account, one press at a time")


main()
