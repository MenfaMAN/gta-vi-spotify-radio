"""Offsets of the functions of vise_gameui_api_v1, from VISE's header."""
import re, sys
from pathlib import Path
t = (Path(__file__).resolve().parent.parent / 'ref/VISE/core/include/vise/game_ui.hpp').read_text(encoding='utf-8')
a = t.index('typedef struct vise_gameui_api_v1 {') if 'typedef struct vise_gameui_api_v1 {' in t else t.index('struct vise_gameui_api_v1 {')
b = t.index('} vise_gameui_api_v1;', a)
body = re.sub(r'/\*.*?\*/', '', t[a:b], flags=re.S)
names = re.findall(r'\(\s*VISE_CALL\s*\*\s*(\w+)\s*\)', body)
want = sys.argv[1:]
for i, n in enumerate(names):
    if not want or n in want:
        print(24 + 8 * i, n)
print('size', 24 + 8 * len(names))
