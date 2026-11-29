# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block with pairs and `parasitic_symmetry()` drawn from a script,
cut_across.stk.star, cut between its rows across its axis into two subcells
(procedural_layouts.md, "Subcells"), as subcell_test's `cut_paired` is cut
from its diagram: `upper`, the input pair M1 and M2, whose drains, xn and
xp, drive the gates of `lower`'s pair, M3 and M4. Each subcell draws its
pair about its own axis, at its x = 0, and stands alone in its row of cells,
mirrored, with that axis on the block's; xn and xp cross the cut, at pins
that are each other's images, and vss too, at a pin at each end of each
subcell's tap rail, and the block's own wires join them, one side's the
image of the other's, which its symmetry test compares as any wire. A fixture of the
cut's symmetry, which simulates nothing. It has no layout code of its own."""

ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
nmos("M1", "core", d = "xn", g = "inp", s = "vss", b = "vss", **unit)
nmos("M2", "core", d = "xp", g = "inn", s = "vss", b = "vss", **unit)
nmos("M3", "core", d = "outn", g = "xn", s = "vss", b = "vss", **unit)
nmos("M4", "core", d = "outp", g = "xp", s = "vss", b = "vss", **unit)

intents([
    symmetric("M1", "M2"),
    symmetric("M3", "M4"),
    parasitic_symmetry(),
    minimal_match(["M1", "M2"]),
    minimal_match(["M3", "M4"]),
])
