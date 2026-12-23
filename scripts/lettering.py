"""Makes plugin/pane/glyphs.luau: Anybody's outlines, widest and heaviest, as SVG paths.

    curl -fLo Anybody.ttf 'https://raw.githubusercontent.com/google/fonts/main/ofl/anybody/Anybody%5Bwdth%2Cwght%5D.ttf'
    uv run --with fonttools scripts/lettering.py Anybody.ttf

Tern's panes cannot load a typeface, but their canvas draws paths. Capitals are 100 units high.
"""

import json
import sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

font = instantiateVariableFont(TTFont(sys.argv[1]), {"wdth": 150, "wght": 900})
glyphs, names = font.getGlyphSet(), font.getBestCmap()
scale = 100 / font["OS/2"].sCapHeight
with open("plugin/pane/glyphs.luau", "w") as out:
    out.write("-- Made by scripts/lettering.py from Anybody, under the SIL Open Font License. { width, path }\nreturn {\n")
    for code in range(32, 127):
        glyph = glyphs[names[code]]
        pen = SVGPathPen(glyphs, ntos=lambda n: str(round(n)))
        glyph.draw(TransformPen(pen, (scale, 0, 0, -scale, 0, 100)))
        out.write(f"\t[{json.dumps(chr(code))}] = {{ {round(glyph.width * scale)}, {json.dumps(pen.getCommands())} }},\n")
    out.write("}\n")
