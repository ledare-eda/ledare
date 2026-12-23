# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image of a branch under mirror_x: an m2 stem from the inp gate's
access right to a junction, a via there up to m3, and an m3 branch up from
the via to a tip; the via's copy at the junction's copy, the stem's copy
turned left and ending there, the branch's copy starting at the via's copy
and still up."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    reach = access("reach", inp, layer = "m2", side = "down")
    joint = junction("joint", layer = "m2")
    stem = segment("stem", reach.landing, joint, layer = "m2", direction = "right")
    lift = via("lift", bottom = "m2", top = "m3", at = joint)
    branch = segment(
        "branch",
        lift,
        junction("tip", layer = "m3"),
        layer = "m3",
        direction = "up",
    )
    other = image(
        "other",
        [reach, stem, lift, branch],
        kind = "mirror_x",
        attach = {inp: inn},
        about = (inp, inn),
    )
    return interface(exports = [expose(port("inp"), stem), expose(port("inn"), other.counterpart(stem))])
