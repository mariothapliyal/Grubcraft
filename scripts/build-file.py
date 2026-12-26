#!/usr/bin/env python3
"""Write SHA256SUMS and build.txt beside the zips of a release.

    build-file.py FOLDER

build.txt is what the game's updater reads (Release::parse in
crates/gc_game/src/updater.rs; docs/10-architecture.md, Updates): the
version, the commit and its time, each zip's size and SHA-256, and the art
files the build needs, which are on the release "art". The Latest and Release
workflows and the update rehearsal write it with this.
"""
import hashlib
import pathlib
import re
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent


def version():
    """The version in the root Cargo.toml."""
    text = (REPO / "Cargo.toml").read_text(encoding="utf-8")
    package = text.split("[workspace.package]", 1)[1]
    return re.search(r'^version = "([^"]+)"', package, re.M).group(1)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            digest.update(block)
    return digest.hexdigest()


def write(folder):
    head = subprocess.run(
        ["git", "-C", str(REPO), "log", "-1", "--format=%H %ct", "HEAD"],
        check=True, capture_output=True, text=True,
    ).stdout.split()
    zips = sorted(folder.glob("Grubcraft-*.zip"))
    if not zips:
        sys.exit(f"no zips in {folder}")
    sums = {z: sha256(z) for z in zips}
    lines = [f"version {version()}", f"commit {head[0]}", f"time {head[1]}"]
    lines += [f"file {z.name} {z.stat().st_size} {s}" for z, s in sums.items()]
    art = (REPO / "assets" / "art.list").read_text(encoding="utf-8")
    lines += [f"art {line}" for line in art.splitlines() if line.strip()]
    files = {
        "SHA256SUMS": [f"{s}  {z.name}" for z, s in sums.items()],
        "build.txt": lines,
    }
    for name, content in files.items():
        text = "\n".join(content) + "\n"
        (folder / name).write_bytes(text.encode())
        print(f"--- {name} ---\n{text}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    write(pathlib.Path(sys.argv[1]))
