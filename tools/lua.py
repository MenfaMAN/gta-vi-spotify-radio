"""Runs Luau in the running game through VISE's loopback debug bridge (test installs only).

  python lua.py "return 1+1"
  python lua.py @file.luau
"""
import json, sys, urllib.request

code = sys.argv[1]
if code.startswith("@"):
    code = open(code[1:], encoding="utf-8").read()
request = urllib.request.Request("http://127.0.0.1:19660/v1/eval", data=json.dumps({"code": code, "timeout_ms": 4000}).encode(), headers={"Content-Type": "application/json"})
try:
    with urllib.request.urlopen(request, timeout=10) as response:
        print(response.read().decode("utf-8", "replace"))
except urllib.error.HTTPError as error:
    print(error.code, error.read().decode("utf-8", "replace"))
