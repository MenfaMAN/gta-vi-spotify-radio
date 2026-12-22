"""Waits until the game is closed, then installs the plugin's normal build.

  python install_when_closed.py [hours to wait at most, default 12]
"""
import subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
hours = float(sys.argv[1]) if len(sys.argv) > 1 else 12


def running():
    return "vodka.exe" in subprocess.run(["tasklist", "/FI", "IMAGENAME eq vodka.exe"], capture_output=True, text=True).stdout


end = time.time() + hours * 3600
while True:
    while running():
        if time.time() > end:
            sys.exit("the game was still running: nothing installed")
        time.sleep(0.5)
    # At once: the game may be started again within seconds.
    done = subprocess.run([sys.executable, str(HERE / "install.py"), "install"], capture_output=True, text=True)
    if done.returncode == 0:
        break
    time.sleep(1)
print(done.stdout.strip().splitlines()[-1])
print(subprocess.run([sys.executable, str(HERE / "install.py"), "status"], capture_output=True, text=True).stdout.strip())
