# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""variant_test's block, of which variants are declared: one transistor, with
its source tied to the bulk, at the sizes of its parameters, drawn from its
stick diagram, sized.stk, of any fingers: below the tap of its source, which is
its bulk, the drains collected on a track below the tap and the gates on a
track below the row, each to its column, d's to the top edge and g's to the
bottom, and s's column beside it, spanning the cell, its vias one cut."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l, fingers = p().fingers)

# The gate's wiring, and the drain's beside it, whose coupling the spec holds
# to a limit of its use's, 0 where the use asks for what only the schematic
# meets (sized.spec, `schematic_only`).
intents([sensitive(net("g")), aggressor(net("d"))])
