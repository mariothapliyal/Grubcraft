"""Not for main: build this commit as version 0.2.0 and update it from the
real, public release."""
import importlib.util, os, pathlib, shutil, subprocess, sys, time
REPO = pathlib.Path(__file__).resolve().parent.parent
os.chdir(REPO)
MAC = sys.platform == "darwin"
p = REPO / "Cargo.toml"
p.write_bytes(p.read_bytes().replace(b'version = "0.2.1"', b'version = "0.2.0"', 1))
env = dict(os.environ, GRUBCRAFT_UPDATES="versions")
subprocess.run(["bash", "scripts/bundle-macos.sh"] if MAC else ["pwsh", "scripts/bundle-windows.ps1"], env=env, check=True)
play = REPO / "target" / "real"; play.mkdir()
if MAC:
    subprocess.run(["ditto", "-x", "-k", "target/Grubcraft-macOS.zip", play], check=True)
    game = play / "Grubcraft.app/Contents/MacOS/grubcraft"; art = play / "Grubcraft.app/Contents/Resources/art"; old = play / ".Grubcraft-old.app"
else:
    shutil.unpack_archive("target/Grubcraft-Windows.zip", play)
    game = play / "Grubcraft/grubcraft.exe"; art = play / "Grubcraft/art"; old = play / "Grubcraft/.update-old.txt"
for f in sorted(art.glob("*.zst"), key=lambda f: f.stat().st_size)[:2]:
    f.unlink()
(play / "s").mkdir()
env = dict(os.environ, GRUBCRAFT_SETTINGS=str(play / "s/settings.ron"), GRUBCRAFT_NO_DIALOGS="1")
def update():
    with open(play / "said.txt", "wb") as out:
        code = subprocess.run([game, "--update"], env=env, stdout=out, stderr=out, timeout=900).returncode
    text = (play / "said.txt").read_text(errors="replace"); print(text, "ended with", code, flush=True)
    return code, text
code, said = update()
assert code == 0 and "updating to Grubcraft 0.2.1" in said
log = play / "s/logs/grubcraft.log"
until = time.time() + 600
while time.time() < until and (old.exists() or not log.exists() or "memory at frame 10" not in log.read_text(errors="replace")):
    time.sleep(2)
print(log.read_text(errors="replace"))
assert not old.exists() and "memory at frame 10" in log.read_text(errors="replace")
subprocess.run(["pkill", "-f", str(game)] if MAC else ["taskkill", "/f", "/im", "grubcraft.exe"])
time.sleep(3)
if MAC:
    subprocess.run(["codesign", "--verify", "--deep", "--strict", play / "Grubcraft.app"], check=True)
code, said = update()
assert code == 0 and "already the newest" in said
print("REAL UPDATE OK")
