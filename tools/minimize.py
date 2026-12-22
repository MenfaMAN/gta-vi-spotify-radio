"""Minimizes the first window with this in its title (a full-screen Remote Desktop keeps the keyboard otherwise).

  python minimize.py "<part of the window title>"
"""
import ctypes, sys
from ctypes import wintypes

user32 = ctypes.windll.user32
wanted = sys.argv[1].lower()
found = []


@ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
def each(window, _):
    length = user32.GetWindowTextLengthW(window)
    if length and user32.IsWindowVisible(window):
        title = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(window, title, length + 1)
        if wanted in title.value.lower():
            found.append((window, title.value))
    return True


user32.EnumWindows(each, 0)
if not found:
    sys.exit(f"no window with '{sys.argv[1]}' in its title")
user32.ShowWindow(wintypes.HWND(found[0][0]), 6)
print("minimized: " + found[0][1])
