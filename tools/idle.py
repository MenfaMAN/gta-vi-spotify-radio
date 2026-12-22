"""Seconds since the last key or mouse input on this PC (ours included)."""
import ctypes
from ctypes import wintypes


class Last(ctypes.Structure):
    _fields_ = [("size", wintypes.UINT), ("time", wintypes.DWORD)]


last = Last(ctypes.sizeof(Last), 0)
ctypes.windll.user32.GetLastInputInfo(ctypes.byref(last))
print(round((ctypes.windll.kernel32.GetTickCount() - last.time) / 1000, 1))
