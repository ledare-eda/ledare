"""The characters of a routing picture, in their written and reviewed forms.

A picture is written in ASCII and kept in Unicode: the formatter rewrites one
into the other column for column, but for labels' arrows, which it writes
against their words. Each layer has one line style in both directions; a via
is the only place where layers connect.
"""

from __future__ import annotations

from typing import Literal, cast

Arm = Literal["l", "r", "u", "d"]
Family = Literal["light", "heavy", "double"]


def _arms(text: str) -> frozenset[Arm]:
    return frozenset(cast(Arm, c) for c in text)


LAYERS = ("m1", "m2", "m3", "m4", "m5")

HORIZONTAL = {"─": "m1", "━": "m2", "═": "m3", "┅": "m4", "┄": "m5"}
VERTICAL = {"│": "m1", "┃": "m2", "║": "m3", "┇": "m4", "┆": "m5"}
HORIZONTAL_GLYPH = {layer: glyph for glyph, layer in HORIZONTAL.items()}
VERTICAL_GLYPH = {layer: glyph for glyph, layer in VERTICAL.items()}

# Bends and branches within one layer borrow the corners of a box family.
FAMILY: dict[str, Family] = {
    "m1": "light",
    "m2": "heavy",
    "m3": "double",
    "m4": "heavy",
    "m5": "light",
}
JOINS: dict[Family, dict[str, frozenset[Arm]]] = {
    "light": {
        "┌": _arms("rd"),
        "┐": _arms("ld"),
        "└": _arms("ru"),
        "┘": _arms("lu"),
        "├": _arms("rud"),
        "┤": _arms("lud"),
        "┬": _arms("lrd"),
        "┴": _arms("lru"),
        "┼": _arms("lrud"),
    },
    "heavy": {
        "┏": _arms("rd"),
        "┓": _arms("ld"),
        "┗": _arms("ru"),
        "┛": _arms("lu"),
        "┣": _arms("rud"),
        "┫": _arms("lud"),
        "┳": _arms("lrd"),
        "┻": _arms("lru"),
        "╋": _arms("lrud"),
    },
    "double": {
        "╔": _arms("rd"),
        "╗": _arms("ld"),
        "╚": _arms("ru"),
        "╝": _arms("lu"),
        "╠": _arms("rud"),
        "╣": _arms("lud"),
        "╦": _arms("lrd"),
        "╩": _arms("lru"),
        "╬": _arms("lrud"),
    },
}
JOIN_ARMS: dict[str, tuple[Family, frozenset[Arm]]] = {
    glyph: (family, arms)
    for family, glyphs in JOINS.items()
    for glyph, arms in glyphs.items()
}
JOIN_GLYPH: dict[tuple[Family, frozenset[Arm]], str] = {
    (family, arms): glyph for glyph, (family, arms) in JOIN_ARMS.items()
}

# A crossing shows both lines where box drawing has a glyph for the pair, by
# the families of the vertical and the horizontal line; elsewhere it shows the
# upper one.
CROSSING_GLYPH: dict[tuple[Family, Family], str] = {
    ("light", "heavy"): "┿",
    ("heavy", "light"): "╂",
    ("light", "double"): "╪",
    ("double", "light"): "╫",
}
CROSSINGS = frozenset(CROSSING_GLYPH.values())

VIA = "•"
# A via that lands a column on a collector's track, anywhere along it,
# where its column stands: no contact's via, as a `•` on a collector is.
# ASCII writes it `%`.
LANDING = "◆"
ASCII_LANDING = "%"
RAIL = "─"  # A tap's rail is native m1.
UP, DOWN, BOTH = "↑", "↓", "↕"
DIODE = "+"  # net.sd+g: the sd contacts strapped to the gate

ASCII_HORIZONTAL = "-"
ASCII_VERTICAL = "|"
ASCII_JOINT = "*"
ASCII_CROSSING = "+"
ASCII_RAIL = "="
ASCII_UP, ASCII_DOWN, ASCII_BOTH = "^", "v", ":"

# An arrow alone at a run's end, pointing out of the picture: the run goes on
# to the cell's edge on that side. ↑ and ↓ are also labels' arrows, which
# stand against their words.
Side = Literal["top", "bottom", "left", "right"]
EDGE_GLYPH: dict[Side, str] = {"top": "↑", "bottom": "↓", "left": "←", "right": "→"}
ASCII_LEFT, ASCII_RIGHT = "<", ">"
EDGE_ARROWS: dict[str, Side] = {
    **{glyph: side for side, glyph in EDGE_GLYPH.items()},
    ASCII_UP: "top",
    ASCII_DOWN: "bottom",
    ASCII_LEFT: "left",
    ASCII_RIGHT: "right",
}

# A run that ends at nothing, in the middle of the picture, where its image
# under a symmetry declaration is: a hollow dot as its last cell (━━━◦),
# one for every layer and way. The one run it touches says which way that
# run goes out there. Like an arrow, it names no layer, so its run shows its
# layer in a cell of its own. ASCII writes it `.`.
END = "◦"
ASCII_END = "."

OPPOSITE: dict[Arm, Arm] = {"l": "r", "r": "l", "u": "d", "d": "u"}
STEP: dict[Arm, tuple[int, int]] = {
    "l": (0, -1),
    "r": (0, 1),
    "u": (-1, 0),
    "d": (1, 0),
}


DIGITS = "".join(layer[1:] for layer in LAYERS)


def layer_of_digit(digit: str) -> str:
    return "m" + digit


def layer_index(layer: str) -> int:
    return LAYERS.index(layer)
