"""Checks, on the game file on disk, that every game function the plugin calls starts with the bytes it expects."""
import re, struct, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from local import GAME_EXE as EXE
SRC = Path(__file__).resolve().parent.parent / "plugin" / "src" / "larp"
f = open(EXE, "rb")
head = f.read(0x1000)
pe = struct.unpack_from("<I", head, 0x3C)[0]
stamp = struct.unpack_from("<I", head, pe + 8)[0]
nsec = struct.unpack_from("<H", head, pe + 6)[0]
opt = struct.unpack_from("<H", head, pe + 20)[0]
size_of_image = struct.unpack_from("<I", head, pe + 24 + 56)[0]
secs = []
for i in range(nsec):
    o = pe + 24 + opt + i * 40
    name = head[o:o + 8].rstrip(b"\0").decode()
    vsize, va, rsize, raw = struct.unpack_from("<IIII", head, o + 8)
    secs.append((name, va, vsize, raw, rsize))
print(f"PE timestamp {stamp} (ViceHook's 1.0.2.1: 1794606036), SizeOfImage {size_of_image} (VISE's 1.0.2.1: 184995840)")
def read(rva, n):
    for name, va, vsize, raw, rsize in secs:
        if va <= rva < va + max(vsize, rsize):
            f.seek(raw + rva - va); return f.read(n)
    return b""
bad = total = 0
for path in sorted(SRC.glob("*.rs")):
    text = path.read_text(encoding="utf-8")
    consts = {m.group(1): int(m.group(2).replace("_", ""), 16) for m in re.finditer(r"const (\w+): u64 = (0x[0-9A-Fa-f_]+);", text)}
    arrays = {m.group(1): bytes(int(b, 16) for b in re.findall(r"0x[0-9a-fA-F]{2}", m.group(2))) for m in re.finditer(r"const (\w+): \[u8; \d+\] = \[([^\]]+)\];", text)}
    pairs = [(m.group(1), bytes(int(b, 16) for b in re.findall(r"0x[0-9a-fA-F]{2}", m.group(2)))) for m in re.finditer(r"\((\w+), \[((?:0x[0-9a-fA-F]{2},? ?){8})\]\)", text)]
    for name, code in arrays.items():
        for suffix in ("_CODE", "_PROLOGUE"):
            if name.endswith(suffix) and name[: -len(suffix)] in consts:
                pairs.append((name[: -len(suffix)], code))
    for name, code in pairs:
        total += 1
        found = read(consts[name], len(code))
        ok = found == code
        bad += not ok
        if not ok or "-v" in sys.argv:
            print(f"{'ok ' if ok else 'BAD'} {path.name:12} {name:18} {consts[name]:#010x} expects {code.hex()} found {found.hex()}")
print(f"{total - bad} of {total} function starts match")
