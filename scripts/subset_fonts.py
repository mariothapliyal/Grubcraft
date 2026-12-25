#!/usr/bin/env python3
"""Cut the interface's two faces, and the war scroll's, down to what the game draws.

Usage: subset_fonts.py CORMORANT_LATIN CORMORANT_LATIN_EXT FIRA_LATIN FIRA_LATIN_EXT
       subset_fonts.py IM_FELL_ENGLISH

The inputs are the 700 and 500 weight files of the npm packages
@fontsource/cormorant-sc and @fontsource/fira-sans-condensed (files/*.woff), which
split each face by script; the two halves are joined here. IM Fell English is
the whole face, IMFeENrm28P.ttf from https://github.com/google/fonts.

Writes crates/gc_type/fonts/*.ttf. Needs fontTools. The digits are pointed
at the face's lining, tabular figures, so numbers that change keep their width
without the game reading any layout tables, and the tables it does not read
(kerning, ligatures, hinting) are dropped.
"""

import pathlib
import sys
import tempfile

from fontTools import subset
from fontTools.merge import Merger
from fontTools.ttLib import TTFont

OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/gc_type/fonts"
# Basic Latin, Latin-1, Latin Extended-A, then the punctuation the game uses.
KEEP = [*range(0x20, 0x7F), *range(0xA0, 0x180)]
KEEP += [0x2013, 0x2014, 0x2018, 0x2019, 0x201A, 0x201C, 0x201D, 0x201E]
KEEP += [0x2022, 0x2026, 0x2190, 0x2191, 0x2192, 0x2193, 0x2212]


def figures(font, feature):
    """Glyph name to glyph name, from one of the face's digit features."""
    table = font["GSUB"].table
    lookups = set()
    for record in table.FeatureList.FeatureRecord:
        if record.FeatureTag == feature:
            lookups.update(record.Feature.LookupListIndex)
    swaps = {}
    for index in sorted(lookups):
        for sub in table.LookupList.Lookup[index].SubTable:
            sub = getattr(sub, "ExtSubTable", sub)
            swaps.update(getattr(sub, "mapping", {}))
    return swaps


def cut(source, out):
    font = TTFont(source)
    # Lining figures (Cormorant's own go up and down), then tabular ones.
    swaps = "GSUB" in font
    lining, tabular = (figures(font, f) if swaps else {} for f in ("lnum", "tnum"))
    for table in font["cmap"].tables:
        for code in range(ord("0"), ord("9") + 1):
            if code in table.cmap:
                name = lining.get(table.cmap[code], table.cmap[code])
                table.cmap[code] = tabular.get(name, name)
    options = subset.Options()
    options.layout_features = []
    options.hinting = False
    options.name_IDs = [0, 1, 2, 4, 6, 13, 14]
    options.drop_tables += ["GSUB", "GPOS", "GDEF", "kern", "FFTM", "DSIG"]
    cutter = subset.Subsetter(options)
    cutter.populate(unicodes=KEEP)
    cutter.subset(font)
    font.flavor = None
    font.save(out)


def join(sources, name):
    with tempfile.TemporaryDirectory() as temp:
        parts = []
        for i, source in enumerate(sources):
            parts.append(f"{temp}/{i}.ttf")
            cut(source, parts[-1])
        font = Merger().merge(parts) if len(parts) > 1 else TTFont(parts[0])
    # A rebuild must give the same bytes.
    font.recalcTimestamp = False
    font["head"].created = font["head"].modified = 3_600_000_000
    font.save(OUT / name)


if __name__ == "__main__":
    if len(sys.argv) == 2:
        join(sys.argv[1:], "im-fell-english.ttf")
        sys.exit()
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    join(sys.argv[1:3], "cormorant-sc-700.ttf")
    join(sys.argv[3:5], "fira-sans-condensed-500.ttf")
