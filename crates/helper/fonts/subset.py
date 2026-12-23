"""Makes the fonts here from the variable Anybody (https://github.com/google/fonts, ofl/anybody):

    uv run --with fonttools --with uharfbuzz subset.py Anybody.ttf 150 900 Anybody-Wide-Black.ttf
    uv run --with fonttools --with uharfbuzz subset.py Anybody.ttf 100 600 Anybody-SemiBold.ttf

Keeps Latin letters and punctuation, and turns the kerning into the old `kern` table, which is the
one ab_glyph reads.
"""

import itertools
import os
import sys

import uharfbuzz as hb
from fontTools import subset
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0
from fontTools.varLib.instancer import instantiateVariableFont

RANGES = """20-7e a0-17f 218-21b 300-304 306-308 30a-30c 327-328 1e80-1e85 1e9e 1ea0-1ef9 2010-2015
2018-201e 2020-2022 2026 2030 2039-203a 20ac 2122 2212"""

variable, wide, heavy, out = sys.argv[1:]
source = out + ".whole"
instantiateVariableFont(TTFont(variable), {"wdth": float(wide), "wght": float(heavy)}).save(source)
wanted = []
for part in RANGES.split():
    first, _, last = part.partition("-")
    wanted += range(int(first, 16), int(last or first, 16) + 1)

options = subset.Options()
options.layout_features = []
options.hinting = False
options.glyph_names = False
options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
options.drop_tables += ["GPOS", "GSUB", "GDEF", "STAT", "meta"]
font = TTFont(source)
subsetter = subset.Subsetter(options)
subsetter.populate(unicodes=wanted)
subsetter.subset(font)
glyphs = font.getBestCmap()
for table in font["cmap"].tables:
    if table.isUnicode():
        # The hyphens of their own, which Anybody may lack.
        table.cmap.update({0x2010: glyphs[0x2D], 0x2011: glyphs[0x2D]})

shaper = hb.Font(hb.Face(hb.Blob.from_file_path(source)))


def width(text):
    buffer = hb.Buffer()
    buffer.add_str(text)
    buffer.guess_segment_properties()
    hb.shape(shaper, buffer, {"kern": True, "liga": False, "calt": False})
    return sum(position.x_advance for position in buffer.glyph_positions)


letters = [chr(c) for c in range(0x21, 0x7F) if chr(c) not in "#$%&*+<=>@[]^`{|}~\\"] + ["’", "…"]
kern = KernTable_format_0()
kern.version, kern.apple, kern.tupleIndex, kern.coverage = 0, False, None, 1
kern.kernTable = {}
for a, b in itertools.product(letters, repeat=2):
    amount = width(a + b) - width(a) - width(b)
    # Less than this nobody sees.
    if abs(amount) >= 8:
        kern.kernTable[glyphs[ord(a)], glyphs[ord(b)]] = amount
font["kern"] = newTable("kern")
font["kern"].version = 0
font["kern"].kernTables = [kern]
font.save(out)
os.remove(source)
