"""Prints the title and process of the window in front."""
import ctypes
from ctypes import wintypes

user32 = ctypes.windll.user32
hwnd = user32.GetForegroundWindow()
text = ctypes.create_unicode_buffer(300)
user32.GetWindowTextW(hwnd, text, 300)
pid = wintypes.DWORD()
user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
print(repr(text.value), pid.value)
