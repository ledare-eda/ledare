# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block whose spec measures its layout, for testing `ledare_block`: one
transistor, with its source tied to the bulk, drawn from its stick diagram,
measured.stk: below the tap of its source, which is its bulk, its source and
drain of one contact each, the drains collected on a track below the tap and
the gates on a track below the row, each to its column, d's to the top edge and
g's to the bottom, and s's column beside it, spanning the cell."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = 2 * p().l, l = p().l)
