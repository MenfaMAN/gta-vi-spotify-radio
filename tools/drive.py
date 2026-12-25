"""Drives the game window for a test: real key presses (scancodes), and a screenshot of the screen.

  python drive.py focus
  python drive.py keys enter:120 wait:800 left:1500 "left+q:200"     name:milliseconds held; + holds several
  python drive.py shot F:/out.png [width]

Keys only go out while the game window is the foreground window; it is brought there first and the
script stops if another window takes over.
"""
import ctypes, os, sys, time
from ctypes import wintypes

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32
user32.SetProcessDPIAware()

SCAN = {
    "enter": 0x1C, "esc": 0x01, "space": 0x39, "tab": 0x0F, "shift": 0x2A, "ctrl": 0x1D, "backspace": 0x0E,
    "left": 0xE04B, "right": 0xE04D, "up": 0xE048, "down": 0xE050, "aup": 0xE048, "adown": 0xE050,
    "home": 0xE047, "end": 0xE04F, "pageup": 0xE049, "pagedown": 0xE051, "insert": 0xE052, "delete": 0xE053,
    "comma": 0x33, "period": 0x34, "minus": 0x0C, "equals": 0x0D, "lbracket": 0x1A, "rbracket": 0x1B,
    "slash": 0x35, "f7": 0x41, "f11": 0x57, "f": 0x21, "p": 0x19, "q": 0x10, "e": 0x12, "r": 0x13, "c": 0x2E, "w": 0x11, "a": 0x1E, "s": 0x1F, "d": 0x20,
    "m": 0x32, "x": 0x2D, "y": 0x15, "z": 0x2C, "t": 0x14, "g": 0x22, "h": 0x23, "v": 0x2F, "b": 0x30,
    "1": 0x02, "2": 0x03, "3": 0x04, "i": 0x17, "j": 0x24, "k": 0x25, "l": 0x26, "n": 0x31, "u": 0x16, "o": 0x18,
}


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class INPUT(ctypes.Structure):
    class _U(ctypes.Union):
        _fields_ = [("ki", KEYBDINPUT), ("pad", ctypes.c_byte * 32)]
    _anonymous_ = ("u",)
    _fields_ = [("type", wintypes.DWORD), ("u", _U)]


def send(scan, up):
    flags = 0x0008 | (0x0002 if up else 0) | (0x0001 if scan > 0xFF else 0)
    item = INPUT(type=1)
    item.ki = KEYBDINPUT(0, scan & 0xFF, flags, 0, 0)
    user32.SendInput(1, ctypes.byref(item), ctypes.sizeof(INPUT))


def game_window():
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        text = ctypes.create_unicode_buffer(300)
        user32.GetWindowTextW(hwnd, text, 300)
        # Another runner's window: GAME_TITLE names a part of its title (LarpCity: "LarpCity").
        if os.environ.get("GAME_TITLE", "| VODKA") in text.value and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(each, 0)
    return found[0] if found else None


def client_box(hwnd):
    """The game's picture on the screen, without the window's frame: left, top, right, bottom."""
    rect, corner = wintypes.RECT(), wintypes.POINT(0, 0)
    user32.GetClientRect(hwnd, ctypes.byref(rect))
    user32.ClientToScreen(hwnd, ctypes.byref(corner))
    return corner.x, corner.y, corner.x + rect.right, corner.y + rect.bottom


def focus():
    hwnd = game_window()
    if not hwnd:
        sys.exit("no game window")
    if user32.GetForegroundWindow() == hwnd:
        return hwnd
    send(0x38, False)  # a tap of Alt lets this process take the foreground
    send(0x38, True)
    user32.SetForegroundWindow(hwnd)
    for _ in range(40):
        if user32.GetForegroundWindow() == hwnd:
            time.sleep(0.4)
            return hwnd
        time.sleep(0.05)
    # A window that keeps the keyboard to itself (Remote Desktop, even minimised) does not give way to
    # that: its input is joined to ours for the moment of asking.
    front = user32.GetForegroundWindow()
    theirs, ours = user32.GetWindowThreadProcessId(front, None), ctypes.windll.kernel32.GetCurrentThreadId()
    user32.AttachThreadInput(ours, theirs, True)
    user32.BringWindowToTop(hwnd)
    user32.SetForegroundWindow(hwnd)
    user32.AttachThreadInput(ours, theirs, False)
    for _ in range(40):
        if user32.GetForegroundWindow() == hwnd:
            time.sleep(0.4)
            return hwnd
        time.sleep(0.05)
    sys.exit("the game window did not come to the front")


def keys(steps):
    unknown = [part for step in steps for part in step.partition(":")[0].split("+") if part not in SCAN and part not in ("wait", "down", "up", "shot", "set", "look", "mouse")]
    unknown += [step.partition(":")[2] for step in steps if step.startswith(("down:", "up:")) and step.partition(":")[2] not in SCAN]
    if unknown:
        sys.exit(f"unknown keys {unknown}: nothing sent")
    hwnd = focus()
    held = set()
    try:
        run(steps, hwnd, held)
    finally:
        for scan in held:
            send(scan, True)


def run(steps, hwnd, held):
    for step in steps:
        name, _, ms = step.partition(":")
        ms = int(ms) if ms.isdigit() else 100
        if name == "wait":
            time.sleep(ms / 1000)
            continue
        if name in ("down", "up"):  # down:left ... up:left keeps a key held across steps
            _, _, key = step.partition(":")
            send(SCAN[key], name == "up")
            (held.discard if name == "up" else held.add)(SCAN[key])
            time.sleep(0.05)
            continue
        if name == "shot":  # shot:F:/path.png
            shot(step.partition(":")[2])
            continue
        if name == "set":  # set:key=value: a line of the plugin's settings (a debug build reads them again twice a second)
            key, _, value = step.partition(":")[2].partition("=")
            from local import APP  # the game's folder, as local.json names it
            ini = os.path.join(str(APP), "plugins", "spotify_radio.ini")
            with open(ini, encoding="utf-8") as file:
                kept = [line for line in file.read().splitlines() if line.split("=")[0].strip() != key.strip()]
            with open(ini, "w", encoding="utf-8") as file:
                file.write("\n".join(kept + [f"{key.strip()} = {value.strip()}"]) + "\n")
            time.sleep(0.75)
            continue
        if name == "mouse":  # mouse:down ... mouse:up: the left button (the club's own dance)
            user32.mouse_event(0x0004 if step.endswith("up") else 0x0002, 0, 0, 0, 0)
            time.sleep(0.05)
            continue
        if name == "look":  # look:dx,dy,n,ms: the mouse moved by dx,dy counts in n moves, ms apart (turns the camera)
            dx, dy, moves, pause = [int(part) for part in step.partition(":")[2].split(",")]
            for _ in range(moves):
                user32.mouse_event(0x0001, dx // moves, dy // moves, 0, 0)
                time.sleep(pause / 1000)
            continue
        if user32.GetForegroundWindow() != hwnd:
            sys.exit(f"another window took over before {step}: stopped")
        scans = [SCAN[part] for part in name.split("+")]
        for scan in scans:
            send(scan, False)
            time.sleep(0.03)
        time.sleep(ms / 1000)
        for scan in reversed(scans):
            send(scan, True)
        time.sleep(0.06)


def shot(path, width=None):
    width = width or int(os.environ.get("SHOT_WIDTH", 1600))  # of the saved picture; the screen is scaled down to it
    from PIL import ImageGrab
    # SHOT_GAME: the game's picture alone, not the rest of the screen.
    hwnd = game_window() if os.environ.get("SHOT_GAME") else None
    image = ImageGrab.grab(bbox=client_box(hwnd) if hwnd else None, all_screens=bool(hwnd))
    if image.width > width:
        image = image.resize((width, round(image.height * width / image.width)))
    image.save(path)
    print(path, image.size)


if __name__ == "__main__":
    command = sys.argv[1]
    if command == "focus":
        focus()
    elif command == "keys":
        keys(sys.argv[2:])
    elif command == "shot":
        shot(sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else 1600)
