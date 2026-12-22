"""Asks the game window to close, the way its close button does, and waits for the process to go."""
import ctypes, subprocess, sys, time
sys.path.insert(0, __file__.replace("\\", "/").rsplit("/", 1)[0])
import drive

hwnd = drive.game_window()
if not hwnd:
    sys.exit("no game window")
ctypes.windll.user32.PostMessageW(hwnd, 0x0010, 0, 0)
for _ in range(60):
    time.sleep(1)
    if "vodka.exe" not in subprocess.run(["tasklist", "/FI", "IMAGENAME eq vodka.exe", "/NH"], capture_output=True, text=True).stdout:
        print("game closed")
        break
else:
    print("still running after 60 s")
