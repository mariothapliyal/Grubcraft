#!/usr/bin/env python3
"""Make the Shard Mine's being-built looks from its finished model.

    python3 tools/gc_artbake/mine_stages.py SHARED/revamp/choir/shard-mine

The mine is made of loose parts: a stone plinth, two rings on it, spikes round
them and a gem in the middle. Stage 1 is the plinth, stage 2 adds the rings
and stage 3 the spikes; the gem finishes it. Each level of detail is cut the
same way, on the finished model's own maps.
"""

import json
import pathlib
import struct
import sys

import numpy as np

TYPES = {5126: "<f4", 5123: "<u2", 5125: "<u4"}
WIDE = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def read(path):
    data = path.read_bytes()
    size = struct.unpack("<I", data[12:16])[0]
    return json.loads(data[20 : 20 + size]), data[28 + size :]


def values(doc, data, k):
    a = doc["accessors"][k]
    view = doc["bufferViews"][a["bufferView"]]
    assert "byteStride" not in view
    at = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    wide = WIDE[a["type"]]
    return np.frombuffer(data, TYPES[a["componentType"]], a["count"] * wide, at).reshape(-1, wide)


def parts(at, triangles):
    """Which loose part each triangle is of: those that share a corner."""
    _, corner = np.unique(np.round(at, 4), axis=0, return_inverse=True)
    corner = corner.ravel()
    of = list(range(corner.max() + 1))

    def root(x):
        while of[x] != x:
            of[x] = of[of[x]]
            x = of[x]
        return x

    for t in triangles:
        a, b, c = corner[t]
        of[root(b)] = root(a)
        of[root(c)] = root(a)
    return np.array([root(corner[t[0]]) for t in triangles])


def stage_from(lo, hi):
    """The first stage that shows the part between `lo` and `hi`."""
    if hi[0] - lo[0] > 0.7:
        return 1  # the plinth
    if lo[1] > 0:
        return 2  # a ring
    return 4 if hi[1] > 0.2 else 3  # the gem, or a spike


def write(path, doc, arrays, indices):
    doc = json.loads(json.dumps(doc))
    prim = doc["meshes"][0]["primitives"][0]
    doc["accessors"], doc["bufferViews"], blob = [], [], b""
    for name, a in [*arrays.items(), ("indices", indices)]:
        view = {"buffer": 0, "byteOffset": len(blob), "byteLength": a.nbytes, "target": 34963 if name == "indices" else 34962}
        doc["bufferViews"].append(view)
        kind = "SCALAR" if name == "indices" else f"VEC{a.shape[1]}"
        one = {"bufferView": len(doc["accessors"]), "componentType": 5125 if name == "indices" else 5126, "count": len(a), "type": kind}
        if name == "POSITION":
            one |= {"min": a.min(0).tolist(), "max": a.max(0).tolist()}
        (prim if name == "indices" else prim["attributes"])[name] = len(doc["accessors"])
        doc["accessors"].append(one)
        blob += a.tobytes()
    doc["buffers"] = [{"byteLength": len(blob)}]
    text = json.dumps(doc).encode()
    text += b" " * (-len(text) % 4)
    path.write_bytes(
        struct.pack("<4sIII4s", b"glTF", 2, 28 + len(text) + len(blob), len(text), b"JSON")
        + text + struct.pack("<I4s", len(blob), b"BIN\0") + blob
    )


def main():
    folder = pathlib.Path(sys.argv[1])
    for level in range(4):
        doc, data = read(folder / f"shard-mine_lod{level}.glb")
        prim = doc["meshes"][0]["primitives"][0]
        arrays = {n: values(doc, data, k) for n, k in prim["attributes"].items()}
        at, triangles = arrays["POSITION"], values(doc, data, prim["indices"]).reshape(-1, 3)
        of = parts(at, triangles)
        first = np.zeros(len(of), int)
        for part in np.unique(of):
            here = at[triangles[of == part]].reshape(-1, 3)
            first[of == part] = stage_from(here.min(0), here.max(0))
        for stage in (1, 2, 3):
            used, indices = np.unique(triangles[first <= stage], return_inverse=True)
            write(
                folder / f"shard-mine_stage{stage}_lod{level}.glb", doc,
                {n: a[used] for n, a in arrays.items()}, indices.ravel().astype("<u4"),
            )
            print(f"stage {stage} level {level}: {len(indices.ravel()) // 3} triangles")


main()
