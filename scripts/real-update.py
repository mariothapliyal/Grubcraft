"""Not for main: download the public version OLD, as a player has it, and let
it update itself to the public version NEW."""
import importlib.util, os, pathlib, shutil, subprocess, sys, time
REPO = pathlib.Path(__file__).resolve().parent.parent
os.chdir(REPO)
MAC = sys.platform == "darwin"
OLD, NEW = os.environ["OLD"], os.environ["NEW"]
name = "Grubcraft-macOS.zip" if MAC else "Grubcraft-Windows.zip"
got = REPO / "target" / name; got.parent.mkdir(exist_ok=True)
subprocess.run(["curl", "-fsSL", "--retry", "3", "-o", got, f"https://github.com/mariothapliyal/grubcraft/releases/download/v{OLD}/{name}"], check=True)
play = REPO / "target" / "real"; play.mkdir()
if MAC:
    subprocess.run(["ditto", "-x", "-k", got, play], check=True)
    game = play / "Grubcraft.app/Contents/MacOS/grubcraft"; art = play / "Grubcraft.app/Contents/Resources/art"; old = play / ".Grubcraft-old.app"
else:
    shutil.unpack_archive(got, play)
    game = play / "Grubcraft/grubcraft.exe"; art = play / "Grubcraft/art"; old = play / "Grubcraft/.update-old.txt"
before = {f.name: f.stat().st_size for f in art.iterdir()}
(play / "s").mkdir()
env = dict(os.environ, GRUBCRAFT_SETTINGS=str(play / "s/settings.ron"), GRUBCRAFT_NO_DIALOGS="1")
def update():
    with open(play / "said.txt", "wb") as out:
        code = subprocess.run([game, "--update"], env=env, stdout=out, stderr=out, timeout=900).returncode
    text = (play / "said.txt").read_text(errors="replace"); print(text, "ended with", code, flush=True)
    return code, text
code, said = update()
assert code == 0 and f"updating to Grubcraft {NEW}" in said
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
assert {f.name: f.stat().st_size for f in art.iterdir()} == before, "the art changed"
print("REAL UPDATE OK")
