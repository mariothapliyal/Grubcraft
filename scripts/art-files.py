#!/usr/bin/env python3
"""The art files that lie beside the game (docs/52-model-deliveries.md,
"Shipping the packs beside the game").

    art-files.py fetch            get the files assets/art.list names into
                                  assets/art/, and check each
    art-files.py publish FOLDER   put the files `gc_artbake --ship` wrote to
                                  FOLDER on the art release

`fetch` is what a build of the game does first; with an empty list there is
nothing to get. It keeps files that are already there and whole, and removes
those the list no longer names.

`publish` makes files public for good, for anyone to download, so it is only
ever run by hand and asks for --public. It adds the files the release lacks
and never removes one, because builds already out there name it.
"""
import argparse
import concurrent.futures
import hashlib
import pathlib
import subprocess
import sys
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
LIST = ROOT / "assets" / "art.list"
OUT = ROOT / "assets" / "art"
REPO = "mariothapliyal/grubcraft"
RELEASE = "art"  # ART in crates/gc_game/src/updater.rs


def read(path):
    """The list's files, by file name (as gc_assets::shipped names them)."""
    files = {}
    for line in path.read_text().splitlines():
        name, _unpacked, size, sha256 = line.split(" ")
        files[f"{name}-{sha256[:16]}.pak.zst"] = (int(size), sha256)
    return files


def whole(path, size, sha256):
    if not path.is_file() or path.stat().st_size != size:
        return False
    # Not hashlib.file_digest: a Mac's own Python is too old for it.
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            digest.update(chunk)
    return digest.hexdigest() == sha256


def get(name, size, sha256, out):
    path = out / name
    if whole(path, size, sha256):
        return 0
    url = f"https://github.com/{REPO}/releases/download/{RELEASE}/{name}"
    part = path.with_suffix(".part")
    for wait in (2, 8, 30, None):
        try:
            with urllib.request.urlopen(url, timeout=60) as r, open(part, "wb") as f:
                while chunk := r.read(1 << 20):
                    f.write(chunk)
            if not whole(part, size, sha256):
                raise OSError("it is not what the list says")
            part.replace(path)
            return size
        except OSError as e:
            if wait is None:
                part.unlink(missing_ok=True)
                tip = ""
                if "CERTIFICATE_VERIFY_FAILED" in str(e):
                    tip = (
                        "\nThis Python has no certificates of its own. Say where they"
                        " are, on a Mac: SSL_CERT_FILE=/etc/ssl/cert.pem"
                    )
                raise SystemExit(f"{name}: {e}{tip}") from e
            time.sleep(wait)


def fetch():
    files = read(LIST)
    if not files:
        print("assets/art.list is empty: this build has no art files")
        return
    OUT.mkdir(exist_ok=True)
    for old in OUT.iterdir():
        if old.name not in files:
            old.unlink()
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        got = list(pool.map(lambda f: get(f[0], *f[1], OUT), files.items()))
    print(
        f"{len(files)} art files of {sum(s for s, _ in files.values()) / 1e6:.0f} MB, "
        f"{sum(got) / 1e6:.0f} MB of them fetched"
    )


def publish(folder, public):
    files = read(folder / "art.list")
    for name, (size, sha256) in files.items():
        if not whole(folder / name, size, sha256):
            sys.exit(f"{folder / name} is not what {folder / 'art.list'} says")
    if not public:
        sys.exit(
            f"This would put {len(files)} art files where anyone can download them, for good. "
            "Say --public if the game's owner has agreed to that."
        )

    # The REST interface, not `gh release`: some machines may use only that.
    def gh(*args):
        run = subprocess.run(["gh", "api", *args], capture_output=True, text=True)
        return run.returncode, run.stdout, run.stderr

    def must(*args):
        failed, out, err = gh(*args)
        if failed:
            sys.exit(err or out)
        return out

    release = f"repos/{REPO}/releases"
    failed, id, _ = gh(f"{release}/tags/{RELEASE}", "--jq", ".id")
    if failed:
        notes = "The game's art files, fetched by its builds and its updater. Not a version of the game."
        texts = {"tag_name": RELEASE, "target_commitish": "main", "name": "Art files", "body": notes}
        fields = [a for k, v in texts.items() for a in ("-f", f"{k}={v}")]
        id = must(release, *fields, "-F", "prerelease=true", "--jq", ".id")
    id = id.strip()
    there, page = {}, 1
    while True:
        out = must(
            f"{release}/{id}/assets?per_page=100&page={page}", "--jq", r'.[] | "\(.name) \(.size) \(.state)"'
        )
        there |= dict(line.split(" ", 1) for line in out.splitlines())
        if len(out.splitlines()) < 100:
            break
        page += 1
    # An upload cut short leaves a file of the right name.
    for name, (size, _) in files.items():
        if there.get(name, f"{size} uploaded") != f"{size} uploaded":
            sys.exit(f"{name} on the release is {there[name]}, not {size} bytes: delete it there, then try again")
    missing = [n for n in files if n not in there]
    for name in missing:
        must(
            *("--method", "POST", "-H", "Content-Type: application/octet-stream"),
            *("--input", str(folder / name), "--jq", ".state"),
            f"https://uploads.github.com/{release}/{id}/assets?name={name}",
        )
        print(f"put up {name}")
    print(f"{len(files) - len(missing)} files were there already. Commit art.list as {LIST}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    does = parser.add_subparsers(dest="does", required=True)
    does.add_parser("fetch")
    p = does.add_parser("publish")
    p.add_argument("folder", type=pathlib.Path)
    p.add_argument("--public", action="store_true")
    args = parser.parse_args()
    if args.does == "fetch":
        fetch()
    else:
        publish(args.folder, args.public)


main()
