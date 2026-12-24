"""Clicks the real window through an install and a removal, against a TEST folder, and saves a
picture of every step. The window opens on a desktop of its own: nothing shows on the screen, and
the keyboard stays where it is.

  python window_test.py <AuxVI-Setup.exe> <test game folder> <folder for the pictures> [--pick N]

The test folder must have a (dummy) engine, in it or below it, with the loader's files beside it.
With several engines the window asks which: --pick 2 presses the second. Never name the real game
folder here: this script presses Install and Remove. It ends with 0 when every step showed what
it should and the test folder is the same afterwards as before.
"""
import ctypes, hashlib, struct, subprocess, sys, time, zlib
from ctypes import wintypes
from pathlib import Path

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
HANDLE = ctypes.c_void_p
user32.FindWindowExW.restype = wintypes.HWND
user32.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.GetDC.restype = HANDLE
user32.GetDC.argtypes = [wintypes.HWND]
user32.ReleaseDC.argtypes = [wintypes.HWND, HANDLE]
user32.PrintWindow.argtypes = [wintypes.HWND, HANDLE, wintypes.UINT]
gdi32.CreateCompatibleDC.restype = HANDLE
gdi32.CreateCompatibleDC.argtypes = [HANDLE]
gdi32.CreateCompatibleBitmap.restype = HANDLE
gdi32.CreateCompatibleBitmap.argtypes = [HANDLE, ctypes.c_int, ctypes.c_int]
gdi32.SelectObject.restype = HANDLE
gdi32.SelectObject.argtypes = [HANDLE, HANDLE]
gdi32.GetDIBits.argtypes = [HANDLE, HANDLE, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT]
gdi32.DeleteObject.argtypes = [HANDLE]
gdi32.DeleteDC.argtypes = [HANDLE]

user32.CreateDesktopW.restype = HANDLE
user32.CreateDesktopW.argtypes = [wintypes.LPCWSTR, ctypes.c_void_p, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p]
user32.SetThreadDesktop.argtypes = [HANDLE]
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.WaitForSingleObject.argtypes = [HANDLE, wintypes.DWORD]
kernel32.TerminateProcess.argtypes = [HANDLE, wintypes.UINT]

WIDTH = 760  # the window's inside at 100%
DESKTOP = "auxvi-setup-test"
ENGINES = ["vodka.exe", "larp.exe", "larp-znver5.exe", "clancy.exe", "tequila.exe", "victory-amd.exe"]


class Startup(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("reserved", wintypes.LPWSTR), ("desktop", wintypes.LPWSTR), ("title", wintypes.LPWSTR)]
    _fields_ += [(name, wintypes.DWORD) for name in ("x", "y", "xsize", "ysize", "xchars", "ychars", "fill", "flags")]
    _fields_ += [("show", wintypes.WORD), ("reserved2", wintypes.WORD), ("reserved3", ctypes.c_void_p), ("stdin", HANDLE), ("stdout", HANDLE), ("stderr", HANDLE)]


class Process(ctypes.Structure):
    _fields_ = [("process", HANDLE), ("thread", HANDLE), ("pid", wintypes.DWORD), ("tid", wintypes.DWORD)]


def start(command):
    """Starts a program on a desktop nobody looks at, and moves this script there too."""
    desktop = user32.CreateDesktopW(DESKTOP, None, None, 0, 0x10000000, None)
    if not desktop or not user32.SetThreadDesktop(desktop):
        sys.exit("no desktop of its own could be made for the test")
    how = Startup(cb=ctypes.sizeof(Startup), desktop=DESKTOP)
    made = Process()
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline(command))
    if not kernel32.CreateProcessW(None, line, None, None, False, 0, None, None, ctypes.byref(how), ctypes.byref(made)):
        sys.exit("the program could not be started")
    return made


def window_of(pid, seconds=15):
    """The set-up window of that process, once it is there."""
    end = time.time() + seconds
    while time.time() < end:
        found = None
        while True:
            found = user32.FindWindowExW(None, found, "SpotifyForGtaViSetup", None)
            if not found:
                break
            owner = wintypes.DWORD()
            user32.GetWindowThreadProcessId(found, ctypes.byref(owner))
            if owner.value == pid:
                return found
        time.sleep(0.2)
    sys.exit("the window did not open")


def size(window):
    box = wintypes.RECT()
    user32.GetClientRect(window, ctypes.byref(box))
    return box.right, box.bottom


def png(width, height, bgra):
    rows = bytearray()
    for y in range(height):
        row = bgra[y * width * 4:(y + 1) * width * 4]
        rgb = bytearray(width * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
        rows += b"\x00" + rgb
    rows = bytes(rows)
    part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows, 6)) + part(b"IEND", b"")


def picture(window, file):
    """What the window shows right now, as Windows draws it, into a PNG. Gives the pixels."""
    width, height = size(window)
    screen = user32.GetDC(window)
    memory = gdi32.CreateCompatibleDC(screen)
    bitmap = gdi32.CreateCompatibleBitmap(screen, width, height)
    before = gdi32.SelectObject(memory, bitmap)
    user32.PrintWindow(window, memory, 1 | 2)
    gdi32.SelectObject(memory, before)
    header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = ctypes.create_string_buffer(width * height * 4)
    gdi32.GetDIBits(memory, bitmap, 0, height, pixels, header, 0)
    gdi32.DeleteObject(bitmap)
    gdi32.DeleteDC(memory)
    user32.ReleaseDC(window, screen)
    Path(file).write_bytes(png(width, height, pixels.raw))
    return pixels.raw


def click(window, x, y):
    """A press of the left mouse button at a place given at 100% sizes."""
    scale = size(window)[0] / WIDTH
    where = (int(y * scale) << 16) | int(x * scale)
    for message, keys in [(0x0200, 0), (0x0201, 1), (0x0202, 0)]:
        user32.PostMessageW(window, message, keys, where)
    time.sleep(0.7)


def snapshot(folder):
    return {str(file.relative_to(folder)): hashlib.sha256(file.read_bytes()).hexdigest() for file in sorted(Path(folder).rglob("*")) if file.is_file()}


def main():
    args = sys.argv[1:]
    pick = int(args.pop(args.index("--pick") + 1)) if "--pick" in args else 0
    args = [arg for arg in args if arg != "--pick"]
    if len(args) != 3:
        sys.exit(__doc__)
    exe, game, out = args[0], Path(args[1]), Path(args[2])
    engines = [file for file in game.rglob("*.exe") if file.name.lower() in ENGINES]
    if not engines or any(file.stat().st_size > 4096 for file in engines):
        sys.exit("the test folder needs a small dummy engine: this is never run against a real game")
    out.mkdir(parents=True, exist_ok=True)
    ctypes.WinDLL("shcore").SetProcessDpiAwareness(2)
    before = snapshot(game)
    program = start([str(Path(exe).resolve()), "--folder", str(game.resolve())])
    window = window_of(program.pid)
    time.sleep(1.0)
    placed = lambda: [str(file.relative_to(game)) for file in game.rglob("spotify_radio.asi")]
    choose = [("0-choose", None, lambda: not placed()), ("1-chosen", (380, 131 + 72 * (pick - 1)), lambda: not placed())]
    steps = (choose if pick else [("1-start", None, lambda: not placed())]) + [
        ("2-disclaimer", (628, 609), lambda: not placed()),
        ("3-install-pressed-without-the-tick", (628, 609), lambda: not placed()),
        ("4-ticked", (44, 542), lambda: not placed()),
        ("5-installed", (628, 609), lambda: len(placed()) == 1),
        ("6-check-my-setup", (114, 609), lambda: len(placed()) == 1),
        ("7-remove-page", (264, 609), lambda: len(placed()) == 1),
        ("8-removed", (628, 609), lambda: not placed()),
    ]
    good = True
    seen = []
    for name, where, expected in steps:
        if where:
            click(window, *where)
        pixels = picture(window, out / f"{name}.png")
        fine = expected() and pixels not in seen[-1:] if where and name != "3-install-pressed-without-the-tick" else expected()
        seen.append(pixels)
        good = good and fine
        print(("OK" if fine else "MISSING") + f": {name}, {size(window)[0]} x {size(window)[1]}, plugin file: {', '.join(placed()) or 'none'}", flush=True)
    user32.PostMessageW(window, 0x0010, 0, 0)
    if kernel32.WaitForSingleObject(program.process, 5000) != 0:
        kernel32.TerminateProcess(program.process, 1)
        good = False
        print("MISSING: the window did not close when asked", flush=True)
    same = snapshot(game) == before
    print(("OK" if same else "MISSING") + ": the test folder is the same afterwards as before", flush=True)
    sys.exit(0 if good and same else 2)


main()
