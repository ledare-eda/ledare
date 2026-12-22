# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Stick's image_gaps.stk, as a script states it.

MA's and MB's rows mirrored about the ground rail; the columns of vss and
outp, each held within the rows that it crosses, as the diagram writes them
between the rows' ends; fill mirrored across the middle row, as the
diagram's `mirror_y` asks for it; and the gaps that the diagram's `mirror_y`
keeps each other's images held alike, as Stick's expansion holds them, a to
b with c to d and b to ground with ground to c. The comparison holds the
statements, the withins and the mark to the diagram's; the tracks' wires to
the rows' contacts, which it reads none of, are left out.
"""

# The reason that Stick's expansion gives the gaps that it holds alike.
_WHY = "the diagram's symmetry statements keep the gaps each other's images"

def layout():
    """The rows, and what the diagram's `mirror_y` says of them."""
    a = row("a", "MA", sd = "down")
    b = row("b", "MB", sd = "up")
    ground = rail("ground", net("vss"))
    c = row("c", "MB", sd = "down")
    d = row("d", "MA", sd = "up")
    place_rows([
        a,
        b,
        ground,
        c,
        d,
    ])

    # vss's column from the cell's bottom edge up to a's vss track, and
    # outp's from d's track up to a's.
    bottom = boundary("vss_bottom", layer = "m3", side = "bottom")
    join = via("vss_join", bottom = "m2", top = "m3")
    vss = segment("vss_column", bottom, join, layer = "m3", direction = "up")
    for held in [b, ground, c, d]:
        within(vss, bound(held), points = True)
    lower = via("out_lower", bottom = "m2", top = "m3")
    upper = via("out_upper", bottom = "m2", top = "m3")
    out = segment("out_column", lower, upper, layer = "m3", direction = "up")
    for held in [b, ground, c]:
        within(out, bound(held), points = True)

    top_to_bottom()
    alike([(a, b), (c, d)], why = _WHY)
    alike([(b, ground), (ground, c)], why = _WHY)
