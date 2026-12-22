"""Brings a freshly launched test game to the point of listening: past the player prompt, a car, seated, tuned in.

  python ready.py            (after vodka-launcher --play, test install)
"""
import json, subprocess, sys, time, urllib.request
from pathlib import Path
sys.path.insert(0, __file__.replace("\\", "/").rsplit("/", 1)[0])
import drive

HERE = Path(__file__).resolve().parent
from local import APP

LOG = APP / "vise.log"


def lua(name):
    code = (HERE / "lua" / name).read_text(encoding="utf-8")
    request = urllib.request.Request("http://127.0.0.1:19660/v1/eval", data=json.dumps({"code": code, "timeout_ms": 4000}).encode(), headers={"Content-Type": "application/json"})
    return json.loads(urllib.request.urlopen(request, timeout=10).read().decode())


def logged(text):
    return LOG.is_file() and text in LOG.read_text(encoding="utf-8", errors="replace")


def wait_for(what, check, seconds):
    for _ in range(seconds):
        if check():
            return
        time.sleep(1)
    sys.exit(f"gave up waiting for {what}")


wait_for("the game window", drive.game_window, 120)
time.sleep(40)
drive.keys(["enter:150"])
wait_for("the station on the radio", lambda: logged("stations on the radio"), 180)
time.sleep(3)
drive.keys(["w:300", "wait:1500"])
made = lua("car.luau")
print(made.get("result"))
if "model asked" in str(made.get("result")):
    time.sleep(2)
    print(lua("car.luau").get("result"))
time.sleep(3)
print(lua("seat.luau").get("result"))
drive.keys(["wait:2500", "end:150", "wait:3000"])
print("tuned in:", logged("tuned in"))
