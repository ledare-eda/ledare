# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An RC from a to b, a block, and the parent's own resistor from c to d, 5 um
long: a parent's resistor beside a block, whose drawn mask purposes Magic's GDS
import keeps for extraction and LVS. Its layout is its stick diagram,
rc_and_r.stk."""

ports([inout("a"), inout("b"), inout("c"), inout("d"), ground("vss")])

instance("X1", child("rc"), a = "a", b = "b", vss = "vss")
resistor("R", "poly_high", a = "c", b = "d", body = "vss", l = 5000)
