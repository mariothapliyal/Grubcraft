#!/usr/bin/env python3
"""Rehearse the game updating itself, from a stand-in release on this machine
(docs/10-architecture.md, Updates). Mac and Windows only.

    update-rehearsal.py build        two builds: this version, and one after it
    update-rehearsal.py run          update the first to the second, and check
    update-rehearsal.py serve        serve the second one, to try it by hand

"build" bundles the game twice with the usual scripts, except that both builds
look for updates at a server on this machine (GRUBCRAFT_RELEASES, compiled
in). It leaves target/rehearsal/old, the first one's zip, and
target/rehearsal/new, what the release of the second one holds.

"run" unpacks the old build as a player would, takes two art files away, and
runs `grubcraft --update`, which does what the menu's Update and Restart now
do. First the server hands out a damaged zip, which must change nothing; then
it cuts every download off twice, and the update must come through, start by
itself, draw, and only then clear the old copy away.
"""
import http.server
import importlib.util
import os
import pathlib
import re
import shutil
import subprocess
import sys
import threading
import time

REPO = pathlib.Path(__file__).resolve().parent.parent
WORK = REPO / "target" / "rehearsal"
PORT = 8731
MAC = sys.platform == "darwin"
FULL = "Grubcraft-macOS.zip" if MAC else "Grubcraft-Windows.zip"
SMALL = FULL.replace(".zip", "-without-art.zip")

spec = importlib.util.spec_from_file_location("build_file", REPO / "scripts/build-file.py")
build_file = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build_file)


# ---- The two builds ----


def bundle():
    env = dict(
        os.environ,
        GRUBCRAFT_RELEASES=f"http://127.0.0.1:{PORT}/releases",
        GRUBCRAFT_UPDATES="versions",
    )
    script = ["bash", "scripts/bundle-macos.sh"] if MAC else ["pwsh", "scripts/bundle-windows.ps1"]
    subprocess.run(script, cwd=REPO, env=env, check=True)


def next_version(version):
    a, b, c = version.split(".")
    return f"{a}.{b}.{int(c) + 1}"


def build():
    shutil.rmtree(WORK, ignore_errors=True)
    for name in ("old", "new"):
        (WORK / name).mkdir(parents=True)
    bundle()
    shutil.move(REPO / "target" / FULL, WORK / "old" / FULL)
    changed = [REPO / "Cargo.toml", REPO / "Cargo.lock"]
    before = [f.read_bytes() for f in changed]
    version = build_file.version()
    try:
        text = before[0].decode()
        head, package = text.split("[workspace.package]", 1)
        package = package.replace(f'version = "{version}"', f'version = "{next_version(version)}"', 1)
        changed[0].write_bytes(f"{head}[workspace.package]{package}".encode())
        bundle()
        for name in (FULL, SMALL):
            shutil.move(REPO / "target" / name, WORK / "new" / name)
        build_file.write(WORK / "new")
    finally:
        for file, data in zip(changed, before):
            file.write_bytes(data)


# ---- The stand-in release ----


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    # Hand out zips with a wrong byte in them.
    damaged = False
    # How often to cut each file off half-way.
    cuts = 0

    def __init__(self):
        super().__init__(("127.0.0.1", PORT), Handler)
        self.new = (WORK / "new" / "build.txt").read_text().split("\n")[0].split()[1]
        self.cut = {}
        # What was asked for: (path, first byte).
        self.asked = []


class Handler(http.server.BaseHTTPRequestHandler):
    """The release pages of GitHub, as far as the updater sees them."""

    def log_message(self, *_):
        pass

    def do_GET(self):
        # GitHub sends "the latest release" on to that release's own address.
        if latest := re.fullmatch(r"/releases/latest/download/([\w.-]+)", self.path):
            self.send_response(302)
            self.send_header("Location", f"/releases/download/v{self.server.new}/{latest[1]}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        wanted = re.fullmatch(r"/releases/download/([\w.-]+)/([\w.-]+)", self.path)
        folders = {f"v{self.server.new}": WORK / "new", "art": REPO / "assets" / "art"}
        file = wanted and wanted[1] in folders and folders[wanted[1]] / wanted[2]
        if not file or not file.is_file():
            self.send_error(404)
            return
        size = file.stat().st_size
        start = re.fullmatch(r"bytes=(\d+)-", self.headers.get("Range", ""))
        start = int(start[1]) if start else 0
        self.server.asked.append((self.path, start))
        if start >= size:
            self.send_error(416)
            return
        end = size
        if self.server.cut.get(self.path, 0) < self.server.cuts and size > 10_000:
            self.server.cut[self.path] = self.server.cut.get(self.path, 0) + 1
            end = start + (size - start) // 2
        self.send_response(206 if start else 200)
        if start:
            self.send_header("Content-Range", f"bytes {start}-{size - 1}/{size}")
        self.send_header("Content-Length", str(size - start))
        self.end_headers()
        with open(file, "rb") as f:
            f.seek(start)
            left = end - start
            while left and (block := f.read(min(left, 1 << 20))):
                left -= len(block)
                if self.server.damaged and file.suffix == ".zip" and not left:
                    block = block[:-1] + bytes([block[-1] ^ 1])
                try:
                    self.wfile.write(block)
                except OSError:
                    break
        self.close_connection = True


# ---- The rehearsal ----


def check(ok, what):
    print(f"{'ok' if ok else 'FAIL'}: {what}", flush=True)
    if not ok:
        sys.exit(1)


def wait_for(done, seconds):
    until = time.time() + seconds
    while not done() and time.time() < until:
        time.sleep(1)
    return done()


def run():
    play = WORK / "play"
    shutil.rmtree(play, ignore_errors=True)
    play.mkdir()
    if MAC:
        subprocess.run(["ditto", "-x", "-k", WORK / "old" / FULL, play], check=True)
        game = play / "Grubcraft.app" / "Contents" / "MacOS" / "grubcraft"
        art = play / "Grubcraft.app" / "Contents" / "Resources" / "art"
        kept_old = play / ".Grubcraft-old.app"
    else:
        shutil.unpack_archive(WORK / "old" / FULL, play)
        game = play / "Grubcraft" / "grubcraft.exe"
        art = play / "Grubcraft" / "art"
        kept_old = play / "Grubcraft" / ".update-old.txt"
    settings = play / "settings" / "settings.ron"
    settings.parent.mkdir()
    log = settings.parent / "logs" / "grubcraft.log"
    env = dict(os.environ, GRUBCRAFT_SETTINGS=str(settings), GRUBCRAFT_NO_DIALOGS="1")

    def update():
        began = time.time()
        # Into a file, not a pipe: on Windows the new copy holds the output
        # open for as long as it plays.
        said = play / "said.txt"
        with open(said, "wb") as out:
            done = subprocess.run([game, "--update"], env=env, stdout=out, stderr=out, timeout=900)
        said = said.read_text(errors="replace")
        print(said)
        print(f"--update took {time.time() - began:.0f} s and ended with {done.returncode}")
        return done.returncode, said

    gone = sorted(art.glob("*.zst"), key=lambda f: f.stat().st_size)[:2]
    for file in gone:
        file.unlink()
    exe = game.read_bytes()
    server = Server()
    threading.Thread(target=server.serve_forever, daemon=True).start()

    server.damaged = True
    code, said = update()
    check(code == 1 and "checksum" in said, "a damaged download is refused")
    check(game.read_bytes() == exe and not kept_old.exists(), "and nothing was changed")

    server.damaged = False
    server.cuts = 2
    code, said = update()
    check(code == 0 and f"updating to Grubcraft {server.new}" in said, "the update came through")
    resumed = [path for path, start in server.asked if start]
    check(any(path.endswith(SMALL) for path in resumed), "taking up the download where it was cut off")
    fetched = {path for path, _ in server.asked if "/art/" in path}
    check(len(fetched) == len(gone), "fetching only the art files that were missing")
    check(not any(path.endswith(FULL) for path, _ in server.asked), "and not the whole zip")
    check(game.read_bytes() != exe, "the program is the new one")
    check(all(f.is_file() for f in gone), "the missing art is back")
    if MAC:
        app = play / "Grubcraft.app"
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)

    def log_says(text):
        return log.exists() and text in log.read_text(errors="replace")

    # The new copy was started by the old one. It draws slowly on a machine
    # without a graphics chip.
    check(wait_for(lambda: log_says("memory at frame 1:"), 400), "it started by itself and drew")
    check(wait_for(lambda: not kept_old.exists(), 200), "and then cleared the old copy away")
    print(log.read_text(errors="replace"))
    if MAC:
        subprocess.run(["pkill", "-f", str(game)])
    else:
        subprocess.run(["taskkill", "/f", "/im", "grubcraft.exe"])
    time.sleep(3)
    code, said = update()
    check(code == 0 and "already the newest" in said, "the new version finds nothing newer")


def main():
    if sys.argv[1:] == ["build"]:
        build()
    elif sys.argv[1:] == ["run"]:
        run()
    elif sys.argv[1:] == ["serve"]:
        server = Server()
        print(f"serving Grubcraft {server.new} on port {PORT}; press Ctrl+C to stop")
        server.serve_forever()
    else:
        sys.exit(__doc__)


main()
