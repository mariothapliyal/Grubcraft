#!/usr/bin/env python3
"""Fetch 1K PBR texture sets for the Ultra ground (docs/16-art-sourcing.md) and record where each came from.

Usage: python3 -I fetch.py OUT_DIR SOURCE:ID [SOURCE:ID ...]
  SOURCE is `ambientcg` (ID like Gravel041) or `polyhaven` (ID like leafy_grass).
Each set goes into its own new directory OUT_DIR/SOURCE_ID holding only the maps the baker
reads (colour, GL normal, roughness, ambient occlusion, displacement, all 1K JPG), and
OUT_DIR/SOURCE_ID/SOURCE.txt records the URL, the licence line read from the asset's own
page, the author, the date and the SHA-256 of the download. Downloads are untrusted data:
nothing in them is run, and only the five map names below are taken out of an archive.
Needs network access to ambientcg.com, api.polyhaven.com and dl.polyhaven.org (through the
proxy in HTTPS_PROXY, its CA in the usual variables); TLS is always verified.
"""
import hashlib
import json
import re
import sys
import time
import urllib.request
import zipfile
from datetime import date
from pathlib import Path

AGENT = "grubcraft-asset-fetch/1.0"
MAPS = ("Color", "NormalGL", "Roughness", "AmbientOcclusion", "Displacement")
PH_MAPS = {
    "Color": "Diffuse",
    "NormalGL": "nor_gl",
    "Roughness": "Rough",
    "AmbientOcclusion": "AO",
    "Displacement": "Displacement",
}


def get(url: str, tries: int = 4) -> bytes:
    last = None
    for k in range(tries):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": AGENT})
            with urllib.request.urlopen(req, timeout=120) as r:
                return r.read()
        except Exception as e:  # network errors are retried, then reported
            last = e
            time.sleep(2 * (k + 1))
    raise SystemExit(f"{url}: {last}")


def ambientcg(asset: str, out: Path) -> str:
    page = get(f"https://ambientcg.com/view?id={asset}").decode("utf-8", "replace")
    m = re.search(r"All assets are released under the[^<]*CC0[^<]*", page)
    if not m:
        raise SystemExit(f"{asset}: no CC0 line on the asset page, not using it")
    url = f"https://ambientcg.com/get?file={asset}_1K-JPG.zip"
    data = get(url)
    with zipfile.ZipFile(__import__("io").BytesIO(data)) as z:
        for name in MAPS:
            member = f"{asset}_1K-JPG_{name}.jpg"
            if member not in z.namelist():
                print(f"  {asset}: no {name} map")
                continue
            (out / member).write_bytes(z.read(member))
    return "\n".join(
        [
            "source: ambientCG (https://ambientcg.com)",
            f"asset: {asset}",
            f"page: https://ambientcg.com/view?id={asset}",
            f"download: {url}",
            f"licence line: {m.group(0).strip()}",
            f"sha256 of the zip: {hashlib.sha256(data).hexdigest()}",
        ]
    )


def polyhaven(asset: str, out: Path) -> str:
    info = json.loads(get(f"https://api.polyhaven.com/info/{asset}"))
    page = get(f"https://polyhaven.com/a/{asset}").decode("utf-8", "replace")
    m = re.search(r"CC0 1\.0 Universal - public domain dedication[^\"<]*", page)
    if not m:
        raise SystemExit(f"{asset}: no CC0 line on the asset page, not using it")
    files = json.loads(get(f"https://api.polyhaven.com/files/{asset}"))
    lines = [
        "source: Poly Haven (https://polyhaven.com)",
        f"asset: {asset}",
        f"page: https://polyhaven.com/a/{asset}",
        f"authors: {json.dumps(info.get('authors'))}",
        f"dimensions (API, unit undocumented): {info.get('dimensions')}",
        f"licence line: {m.group(0).strip()}",
    ]
    for ours, theirs in PH_MAPS.items():
        entry = files.get(theirs, {}).get("1k", {}).get("jpg")
        if not entry:
            print(f"  {asset}: no {ours} map")
            continue
        data = get(entry["url"])
        digest = hashlib.sha256(data).hexdigest()
        if hashlib.md5(data).hexdigest() != entry.get("md5", hashlib.md5(data).hexdigest()):
            raise SystemExit(f"{entry['url']}: md5 differs from the API's")
        (out / f"{asset}_{ours}.jpg").write_bytes(data)
        lines.append(f"download: {entry['url']} sha256 {digest}")
    return "\n".join(lines)


def main() -> None:
    root = Path(sys.argv[1])
    for spec in sys.argv[2:]:
        source, asset = spec.split(":", 1)
        out = root / f"{source}_{asset}"
        out.mkdir(parents=True, exist_ok=False)
        print(spec)
        text = {"ambientcg": ambientcg, "polyhaven": polyhaven}[source](asset, out)
        (out / "SOURCE.txt").write_text(f"{text}\nfetched: {date.today()}\n")


if __name__ == "__main__":
    main()
