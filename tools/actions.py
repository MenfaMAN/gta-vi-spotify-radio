"""Which of the game's control actions the exe knows: where an action's hash stands in the file, or with
--table the names (of those given) for every entry of the action table around the radio's.

  python actions.py INPUT_VEH_NEXT_RADIO INPUT_VEH_RADIO_WHEEL ...
  python actions.py --table NAME ...

An action is named by the joaat hash of its name; a name the game does not have is found nowhere.
"""
import re, struct, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from local import GAME_EXE


def joaat(text):
    value = 0
    for byte in text.lower().encode():
        value = (value + byte) % 2**32
        value = (value + (value << 10)) % 2**32
        value ^= value >> 6
    value = (value + (value << 3)) % 2**32
    value ^= value >> 11
    return (value + (value << 15)) % 2**32


data = GAME_EXE.read_bytes()
names = [name for name in sys.argv[1:] if not name.startswith("--")]
if "--table" in sys.argv:
    anchor = data.find(struct.pack("<II", joaat("INPUT_VEH_NEXT_RADIO"), joaat("INPUT_VEH_PREV_RADIO")))
    known = {joaat(name): name for name in names}
    for place in range(anchor - 4 * 12, anchor + 4 * 10, 4):
        value = struct.unpack_from("<I", data, place)[0]
        print(f"{place:#x}  {value:08X}  {known.get(value, '')}")
    every = {struct.unpack_from("<I", data, place)[0] for place in range(anchor - 0x400, anchor + 0x1000, 4)}
    print("of the names given, in the table:", " ".join(sorted(name for name in names if joaat(name) in every)))
else:
    for name in names:
        places = [found.start() for found in re.finditer(re.escape(struct.pack("<I", joaat(name))), data)]
        print(f"{name:32} {joaat(name):08X} {len(places):3}  {' '.join(hex(place) for place in places[:6])}")
