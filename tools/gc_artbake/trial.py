#!/usr/bin/env python3
"""Write baker configs that import every model delivered for the graphics revamp.

    python3 tools/gc_artbake/trial.py SHARED OUT [--only NAME FOLDER,FOLDER,...]

SHARED is the shared assets folder (its `revamp/` holds the deliveries, its
`grubcraft/` today's sources) and OUT a folder outside the repository. Every
model of today's configs that has a delivery is pointed at it, under the name
the game knows it by; those without one go into `kept.ron` as they are and are
told of. Looks that today's game has no model for (damaged, collapse pieces,
scenery) get names of their own. The packs are cut by faction and kind (units,
buildings, walls and works), each under GitHub's 100 MB, with every look of a
model beside the maps it shares and the Ember men, who share a skeleton and its
fight library, in one. `--only` writes NAME.ron with those deliveries alone. Without it, OUT must
hold no other .ron files: an earlier run may have cut the packs otherwise.

Then bake each: gc_artbake --config OUT/x.ron --shared SHARED --out OUT/x.pak
"""

import json
import math
import pathlib
import re
import struct
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
TILES_PER_METRE = 0.606  # what the siege towers' looks and pieces are made in
PACK_BYTES = 90e6
MOST_PIECES = 40  # the pieces a collapse is drawn with
KINDS = "Idle Walk Run Attack Attack2 Hit Die Cheer Shoot Block".split()
TOWERS = {"Seiro", "Phase Arch", "Climbing Hulk", "Bone Belfry"}
# Units drawn by a height of their own, not at today's scale (`sized_like`):
# at that these are longer or wider than the room their unit takes in its
# block (crates/gc_game/src/footprints.rs).
HEIGHTS = {"Gnawer": 0.526, "Burrowers": 0.532, "Butting Grub": 1.54}
# The Gnawer's killing bite was made on a man two thirds its size; drawn an
# eighth smaller, the men it bites are three quarters.
SMALLER = {"Brood bite": ("victim_size: Some(0.6667)", "victim_size: Some(0.75)")}
# Prefixes of today's names whose deliveries are called something else.
KITS = {
    "Resin Ramp": "brood/resin-ramp", "Glass Stair": "choir/glass-stair",
    "Bone Ramp": "concord/earth-ramp", "Earth Ramp": "ember/earth-ramp",
    "Stone Weir": "ember/weir", "Weir Kit": "ember/weir",
    "Ossuary Dam": "concord/weir", "Ossuary Kit": "concord/weir",
    "Glass Sluice": "choir/glass-sluice", "Glass Kit": "choir/glass-sluice",
    "Chitin Dam": "brood/chitin-dam", "Chitin Kit": "brood/chitin-dam",
    "Timber Bridge": "ember/bridge", "Bridge": "ember/bridge",
    "Palisade Kit": "ember/palisade", "Bone Fence Kit L2": "concord/ossuary-wall",
    "Bone Fence Kit L3": "concord/mausoleum-wall", "Bone Fence Kit": "concord/bone-fence",
    "Titan Heart": "wild/heart", "Shrine Stone": "wild/shrine-stone",
    "Rally Pennant": "wild/rally-pennant", "Waystation Ruin": "wild/waystation-ruin",
    "Waystation Crates": "wild/waystation-crates", "Relic Barrow": "wild/relic-barrow",
    "Hermit Hollow": "wild/hermit-hollow", "Titan Scar": "wild/scar",
}
# What to call the looks of folders named alike by two factions.
CALLED = {
    "ember/bridge": "Timber Bridge", "ember/weir": "Stone Weir", "ember/earth-ramp": "Earth Ramp",
    "concord/bridge": "Bone Causeway", "concord/weir": "Ossuary Dam", "concord/earth-ramp": "Bone Ramp",
    "concord/stakes": "Bone Stakes", "concord/barricade": "Coffin Barricade", "ember/barricade": "Cart Barricade",
    # (What `bridge_kit.rs` puts on every bridge of theirs.)
    "ember/bridge-heads": "Bridge", "brood/bridge-heads": "Chitin Span",
    "choir/bridge-heads": "Glass Span", "concord/bridge-heads": "Bone Causeway",
}
LOOKS = {
    "run-a": "", "end": "end-post", "broken": "cracked", "run-broken": "cracked",
    "run-burnt": "burnt", "deck-a": "deck-a|deck|", "deck-burnt": "deck-burnt|deck-withered|deck-cracked",
    "deck-withered": "deck-withered", "whole": "whole|",
}


# The clip files corrected for the Ember men's own skeleton, and the units
# with a file of their own for every way to die (fight-library/FIXED.md).
FIXED = ("ember-men-moves-2 ember-men-katana-3 ember-men-spear-3 men-shield-1 oni-kanabo-1 ember-men-victims-2 "
         "ember-men-victims-3 ember-men-victims-4 ember-men-victims-5 ember-men-victims-6 ember-men-victims-pike-1 "
         "ember-men-reactions-1").split()
EMBER_MEN = {"Katana Samurai", "Yari Ashigaru", "The Ronin", "Hands", "Spectral Samurai", "Oni-Bound"}
OWN_DEATHS = {"Bone Pikes": "bone-pikes", "Grubfolk Militia": "grubfolk-militia",
              "Gravewardens": "gravewardens", "Yumi Ashigaru": "yumi-ashigaru"}


def fixed(text):
    return re.sub(rf"\b({'|'.join(FIXED)})\.glb", r"\1-fixed.glb", text)


# Units the game draws with another's model today, by the one whose rig, clips
# and moves they have.
LIKE = {
    "ember/ronin-blades": ("Ronin Blades", "Katana Samurai"),
    "ember/ronin-bows": ("Ronin Bows", "Yumi Ashigaru"),
    "concord/grubfolk-reeve": ("Grubfolk Reeve", "The Magnate"),
    "concord/village-guard": ("Village Guard", "Grubfolk Militia"),
    "concord/town-watch": ("Town Watch", "Grubfolk Militia"),
    "concord/bazaar-guard": ("Bazaar Guard", "Grubfolk Militia"),
    "concord/grubfolk-slingers": ("Grubfolk Slingers", "Crossbow Auditors"),
    "wild/grubfolk-caravan": ("Grubfolk Caravan", "Caravan"),
}
WORKS = re.compile("wall|gate|fence|palisade|bridge|span|weir|dam$|sluice|ramp|stair|stakes|barricade|bank|moat|ditch|"
                   "channel|levee|curtain|bulwark|resin-ridge|spike-pit|shard-mine|grave-hands|pustule")


def slug(name):
    name = re.sub(r"(?<=[a-z])(?=[A-Z])", "-", name.replace("'", ""))
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def glb(path):
    with open(path, "rb") as f:
        head = f.read(20)
        doc = json.loads(f.read(struct.unpack("<I", head[12:16])[0]))
    return doc, path.stat().st_size


class Deliveries:
    def __init__(self, shared):
        self.root = shared / "revamp"
        self.looks = {}  # "ember/dojo" -> {"": path stem, "stage1": ...}
        for path in sorted(self.root.glob("*/*/*_lod0.glb")):
            folder = f"{path.parts[-3]}/{path.parts[-2]}"
            stem = path.name[: -len("_lod0.glb")]
            look = stem[len(path.parts[-2]) :].strip("_-") if stem.startswith(path.parts[-2]) else stem
            self.looks.setdefault(folder, {})[look.replace("_", "-")] = stem
        self.used = set()
        self.weight = {}  # folder -> its maps' bytes by material, its meshes' by file
        self.maps = {}

    def folder(self, name, source):
        """The delivery for today's model `name`, and which look of it."""
        for prefix in sorted(KITS, key=len, reverse=True):
            if name.startswith(prefix):
                return KITS[prefix], slug(name[len(prefix) :].replace("#", "stage"))
        base = re.sub(r" (#\d|Leaf|Whole|Chunk \d)$", "", name)
        look = slug(name[len(base) :].replace("#", "stage").replace("Chunk ", "piece"))
        faction = next((f for f in ("ember", "choir", "concord", "brood") if f"/{f}/" in source), None)
        alias = slug(pathlib.PurePath(source).parent.name)
        wanted = [slug(base), "the-" + slug(base), alias, slug(base).replace("-", ""), alias.replace("-", "")]
        for w in wanted + [w.replace("-", "_") for w in wanted]:
            for f in (faction, "wild", "ember"):
                if f"{f}/{w}" in self.looks:
                    return f"{f}/{w}", look
        return None, look

    def pick(self, folder, look):
        looks = self.looks.get(folder, {})
        for one in LOOKS.get(look, look).split("|"):
            if one in looks:
                return one
        return None

    def textures(self, folder, stem, albedo=None):
        """The `textures` of a look, and about how many bytes of maps."""
        here = self.root / folder
        doc, _ = glb(here / f"{stem}_lod0.glb")
        shared = {str(pathlib.PurePath(i.get("uri", "")).parent) for i in doc.get("images", [])}
        up = next((s for s in shared if s.startswith("..")), None)
        maps = (here / up).resolve() if up else here
        at = f"shared:revamp/{maps.parent.name}/{maps.name}"
        plants = maps.name in ("_trees", "_undergrowth")
        shaded = maps.name.startswith("_")
        out = [f'albedo: "{at}/{albedo or "albedo"}.png"']
        for name in ("team", "normal", "orm", "emissive", "glass"):
            if (maps / f"{name}.png").exists() and not (plants and name == "team"):
                out.append(f'{name}: Some("{at}/{name}.png")')
        seasons = [s for s in ("Spring", "Autumn", "Winter", "Snow", "Charred")
                   if (maps / f"albedo_{s.lower()}.png").exists()]
        out += [f"{flag}: true" for flag, on in (("cutout", plants), ("shaded", shaded)) if on]
        if seasons:
            out.append(f"seasons: {json.dumps(seasons)}")
        side = self.side(f"{maps.parent.name}/{maps.name}")
        layers = 3 + len(seasons) + (maps / "glass.png").exists()
        return f"textures: Some(({', '.join(out)})),", (at, albedo), layers * side * side * 4 / 3

    def side(self, folder):
        if not self.maps:
            text = (REPO / "assets-src/map-sizes.ron").read_text()
            for side, names in re.findall(r"(\d+): \[(.*?)\]", text, re.S):
                self.maps.update(dict.fromkeys(re.findall(r'"([^"]+)"', names), int(side)))
            self.usual = int(re.search(r"usual: (\d+)", text)[1])
        return self.maps.get(folder, self.usual)

    def weigh(self, folder, stem, key, room):
        maps, meshes = self.weight.setdefault(folder, ({}, {}))
        maps[key] = room
        meshes[stem] = sum((self.root / folder / f"{stem}_lod{n}.glb").stat().st_size for n in range(4)) / 2

    def source(self, folder, stem):
        return f"shared:revamp/{folder}/{stem}_lod0.glb"

    def tall(self, folder, stem):
        doc, _ = glb(self.root / folder / f"{stem}_lod0.glb")
        at = [doc["accessors"][p["attributes"]["POSITION"]] for m in doc["meshes"] for p in m["primitives"]]
        return max(a["max"][1] for a in at) - min(a["min"][1] for a in at)


def rewrite(entry, have):
    """Today's `entry` pointed at its delivery: its folder, or None, and it."""
    name = re.search(r'name: "([^"]+)"', entry)[1]
    old = re.search(r'\bsource: "([^"]+)"', entry)[1]
    folder, wanted = have.folder(name, old)
    look = have.pick(folder, wanted) if folder else None
    if look is None:
        return None, entry
    stem = have.looks[folder][look]
    have.used.add((folder, look))
    textures, key, room = have.textures(folder, stem)
    have.weigh(folder, stem, key, room)
    entry = entry.replace(f'"{old}"', f'"{have.source(folder, stem)}"', 1)
    entry = re.sub(r"\n +(lod_triangles|detail_tile|scale|turn|team|team_hue|team_tolerance): [^\n]*(?=\n)", "", entry)
    entry = re.sub(r"textures: Some\(\((.*?)\)\),", lambda _: textures, entry, count=1, flags=re.S)
    more = "made_lods: true,"
    if "keep_origin: true" in entry:
        if any(name.startswith(t + " ") for t in TOWERS):
            more += f" scale: {TILES_PER_METRE},"
    elif name in HEIGHTS:
        entry = re.sub(r"height: [\d.]+", f"height: {HEIGHTS[name]}", entry, count=1)
    else:
        more += f' sized_like: Some("{old}"),'
    return folder, entry.replace("height:", f"{more}\n            height:", 1)


def beyond(folder, look, stem, albedo, have, name, nodes=()):
    """An entry for a look that no model of today's has."""
    textures, key, room = have.textures(folder, stem, albedo)
    have.weigh(folder, stem, key, room)
    doc, _ = glb(have.root / folder / f"{stem}_lod0.glb")
    clips = {a.get("name") for a in doc.get("animations", [])}
    clips = {k: k for k in KINDS if k in clips} if doc.get("skins") else {}
    return (
        f'        (\n            // {folder}: {look or "whole"} {albedo}\n'
        f'            name: "{name}",\n'
        f'            source: "{have.source(folder, stem)}",\n            made_lods: true,\n'
        + (f"            nodes: {json.dumps(nodes)},\n" if nodes else "")
        + f"            height: {max(have.tall(folder, stem), 0.01):.3f},\n            keep_origin: true,\n"
        f"            clips: {json.dumps(clips)},\n            {textures}\n        ),\n"
    )


def titled(folder, model, look, coat, taken):
    """A name for a look of `model` that today's game has no model of, in the
    pack's 24 bytes. A piece is the model's first 15 letters and "Piece n"."""
    title = lambda t: re.sub(r"[-_]+", " ", t).title()
    look = " ".join(filter(None, (title(look), title(coat[len("albedo") :]).strip())))
    look = re.sub(r"^Piece ?(\d+)$", r"Piece \1", look)
    if look.startswith("Piece "):
        name = f"{model[:15].strip()} {look}"
        if name in taken:
            raise SystemExit(f"two pieces called {name}")
        taken.add(name)
        return name
    if folder.startswith("scenery/_"):
        model = ""
    for n in range(1, 100):
        end = f" {look}" if look else ""
        end += f" {n}" if n > 1 else ""
        name = (model[: 24 - len(end)].strip() + end).strip()[:24]
        if name not in taken:
            taken.add(name)
            return name
    raise SystemExit(f"no name left for {folder} {look}")


def pieces(have, folder, stem):
    """The nodes of a file of collapse pieces, in groups to make a model of.

    The far levels lack the small parts, and a hall falls in hundreds: each
    part rides with the nearest that every level has, and then the smallest
    groups with their nearest until there are few enough to draw."""
    at, size, every = {}, {}, None
    for n in range(4):
        doc, _ = glb(have.root / folder / f"{stem}_lod{n}.glb")
        here = {}
        for node in doc["nodes"]:
            if "mesh" in node:
                here[node["name"]] = node.get("translation", [0, 0, 0])
                boxes = [doc["accessors"][p["attributes"]["POSITION"]] for p in doc["meshes"][node["mesh"]]["primitives"]]
                size.setdefault(node["name"], max(math.dist(b["min"], b["max"]) for b in boxes))
        for name, where in here.items():
            at.setdefault(name, where)
        every = set(here) if every is None else every & set(here)
    groups = {name: [name] for name in at if name in every}
    near = lambda name, among: min(among, key=lambda o: (math.dist(at[name], at[o]), o))
    for name in at:
        if name not in every:
            groups[near(name, groups)].append(name)
    while len(groups) > MOST_PIECES:
        least = min(groups, key=lambda g: (sum(size[n] for n in groups[g]), g))
        gone = groups.pop(least)
        groups[near(least, groups)] += gone
    return list(groups.values())


def library(text, shared):
    """`models.ron`'s move sets, by name: the file each is from, and its moves."""
    sets = {}
    for name, body in re.findall(r'^        "([^"]+)": \(\n(.*?)^        \),', text, re.S | re.M):
        moves = [m.strip().rstrip(",") for m in re.findall(r'\(anim: "[^\n]*\)', body)]
        if name in SMALLER:
            moves = [m.replace(*SMALLER[name]) for m in moves]
        sets[name] = re.search(r'from: "([^"]+)"', body)[1], moves
    return sets


def one_of(name):
    """The unit `name` is another man of: "Katana Samurai b" is a Katana Samurai."""
    return re.sub(" [b-z]$", "", name)


def ember_man(name):
    return one_of(name) in EMBER_MEN or name == "Ronin Blades"


def corrected(name, entry, sets, shared):
    """A unit's `entry` with the corrected clips, adding the sets it then takes."""
    entry = entry.replace("debt-collectors-staggers.glb", "debt-collectors-staggers-fixed.glb")
    took = re.search(r"move_sets: \[(.*?)\]", entry)
    names = re.findall(r'"([^"]+)"', took[1]) if took else []
    base = next((of for n, of in LIKE.values() if n == name), name)
    base = one_of(base)
    own = base if base in OWN_DEATHS else None
    if ember_man(name):
        entry = fixed(entry)
        for n in names:
            sets[f"{n}, fixed"] = fixed(sets[n][0]), sets[n][1]
        names = [f"{n}, fixed" for n in names]
    elif own:
        files = [f"grubcraft/fight-library/foes/{OWN_DEATHS[own]}-deaths{n}-fixed.glb" for n in ("", "-2")]
        mine = {a["name"]: f for f in files for a in glb(shared / f)[0]["animations"]}
        anim = lambda m: re.match(r'\(anim: "([^"]+)"', m)[1]
        now = []
        for n in names:
            source, moves = sets[n]
            theirs, left = [m for m in moves if anim(m) in mine], [m for m in moves if anim(m) not in mine]
            # (A set's moves are all in one of the two files.)
            file = mine[anim(theirs[0])] if theirs else None
            for made, at, some in ((f"{n}, {own}", f"shared:{file}", theirs), (f"{n}, rest", source, left)):
                if some:
                    sets[made] = at, some
                    now.append(made)
        names = now
    if took:
        entry = entry.replace(took[0], f"move_sets: {json.dumps(names)}")
    return entry


def write(path, entries, sets={}):
    used = sorted({n for e in entries for m in re.findall(r"move_sets: \[(.*?)\]", e) for n in re.findall(r'"([^"]+)"', m)})
    told = "".join(
        f'        "{n}": (\n            from: "{sets[n][0]}",\n            moves: [\n'
        + "".join(f"                {m},\n" for m in sets[n][1])
        + "            ],\n        ),\n"
        for n in used
    )
    path.write_text("(\n    models: [\n" + "".join(entries) + "    ],\n    move_sets: {\n" + told + "    },\n)\n")
    print(f"{path.name}: {len(entries)} models")


def main():
    shared, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    only = sys.argv[5].split(",") if len(sys.argv) > 5 else None
    out.mkdir(parents=True, exist_ok=True)
    have = Deliveries(shared)
    each = re.compile(r"^        \(\n.*?^        \),\n?", re.S | re.M)
    named = lambda e: re.search(r'name: "([^"]+)"', e)[1]
    kept, folders = [], {}
    for config in sorted((REPO / "assets-src/buildings").glob("*.ron")):
        for old in each.findall(config.read_text()):
            folder, new = rewrite(old, have)
            (kept if folder is None else folders.setdefault(folder, [])).append(new)

    text = (REPO / "assets-src/models.ron").read_text()
    end = text.find("\n    ],\n") + 1
    sets, units, first = library(text[end:], shared), {}, {}
    for old in each.findall(text[:end]):
        folder, new = rewrite(old, have)
        if folder is None:
            kept.append(new)
            continue
        first.setdefault(folder, new)
        units.setdefault(folder, []).append(new)
    # Another man of a unit has its clips, moves and weapon.
    like = {f: (n, next(e for es in units.values() for e in es if named(e) == of)) for f, (n, of) in LIKE.items() if f in have.looks}
    for folder in have.looks:
        m = re.fullmatch(r"(.+)-([b-z])", folder)
        if m and m[1] in first:
            like[folder] = f"{named(first[m[1]])} {m[2]}", first[m[1]]
    for folder, (name, of) in like.items():
        stem = have.looks[folder][""]
        textures, key, room = have.textures(folder, stem)
        have.weigh(folder, stem, key, room)
        new = re.sub(r'\bsource: "[^"]+"', lambda _: f'source: "{have.source(folder, stem)}"', of, count=1)
        new = re.sub(r"textures: Some\(\((.*?)\)\),", lambda _: textures, new, count=1)
        units[folder] = [new.replace(f'name: "{named(of)}"', f'name: "{name}"', 1)]
        have.used.add((folder, ""))
    for folder, entries in units.items():
        units[folder] = [corrected(named(e), e, sets, shared) for e in entries]

    called = {f: re.sub(r" (#\d|Leaf|Whole|Chunk \d)$", "", named(es[0])) for f, es in [*folders.items(), *units.items()] if f not in KITS.values()}
    taken = {named(e) for es in [*folders.values(), *units.values(), kept] for e in es}
    for folder, looks in have.looks.items():
        for look, stem in looks.items():
            if (folder, look) in have.used:
                continue
            coats = [] if look else sorted((have.root / folder).glob("albedo_*.png"))
            coats = [c.stem for c in coats if c.stem.split("_")[1] in ("bay", "chestnut", "grey")]
            model = CALLED.get(folder) or called.get(folder) or re.sub(r"[-_]+", " ", folder.split("/")[1]).title()
            # Several looks: each coat of a horse, each piece of a building.
            made = [(look, a, ()) for a in coats or ["albedo"]]
            if look == "pieces":
                made = [(f"piece{n}", "albedo", g) for n, g in enumerate(pieces(have, folder, stem), 1)]
            for look, albedo, nodes in made:
                name = titled(folder, model, look, albedo, taken)
                new = beyond(folder, look, stem, albedo, have, name, nodes)
                (units if folder in units else folders).setdefault(folder, []).append(new)

    if only:
        write(out / f"{sys.argv[4]}.ron", [e for f in only for e in units.get(f, []) + folders.get(f, [])], sets)
        return
    configs = {"kept": kept}
    men = {f for f, es in units.items() if any(ember_man(named(e)) for e in es)}
    parts = {}
    for folder in sorted({*folders, *units}, key=lambda f: (f not in men, f)):
        faction, model = folder.split("/")
        kind = "-units" if folder in units else "-walls" if WORKS.search(model) else "-buildings"
        if faction not in ("ember", "choir", "concord", "brood"):
            kind = ""
        mine = parts.setdefault(faction + kind, [])
        maps, meshes = have.weight[folder]
        size = lambda held: sum(meshes.values()) + sum(v for k, v in maps.items() if k not in held)
        if not mine or mine[-1][1] + size(mine[-1][2]) > PACK_BYTES:
            if folder in men and mine:
                raise SystemExit("the Ember men share a skeleton, so they must fit one pack")
            mine.append([[], 0.0, set()])
        part = mine[-1]
        part[1] += size(part[2])
        part[2].update(maps)
        part[0] += units.get(folder, []) + folders.get(folder, [])
    for name, mine in parts.items():
        for n, (entries, _, _) in enumerate(mine, 1):
            configs[f"{name}-{n}" if len(mine) > 1 else name] = entries
    # One left from an earlier cut of the packs would be baked with these, its
    # models twice in the game.
    stale = sorted({p.name for p in out.glob("*.ron")} - {f"{name}.ron" for name in configs})
    if stale:
        sys.exit(f"{out} holds configs that are not of today's packs, so nothing is written; "
                 f"move them (and their .pak files) away: {', '.join(stale)}")
    for name, entries in configs.items():
        write(out / f"{name}.ron", entries, sets)
    print("no delivery yet, left as they are:", ", ".join(map(named, kept)))


if __name__ == "__main__":
    main()
