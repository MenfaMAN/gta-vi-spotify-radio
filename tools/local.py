"""Where things are on this PC, from local.json beside the tools folder (copy local.example.json).
The environment variable RADIO_LOCAL names another such file, for a second set-up."""
import json, os, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
FILE = Path(os.environ.get("RADIO_LOCAL") or HERE / "local.json")
if not FILE.is_file():
    sys.exit(f"{FILE} is missing: copy local.example.json to it and set the paths")
SET = json.loads(FILE.read_text(encoding="utf-8"))
# The folder with vodka.exe, and the game's exe (for the tools that read it).
APP = Path(SET["app"])
GAME_EXE = Path(SET.get("game_exe", ""))
# Lines for the settings file on top of the installer's: {"speaker": "Host", "spotify_logo": "D:/art/tile.png"}
SETTINGS = SET.get("settings", {})
