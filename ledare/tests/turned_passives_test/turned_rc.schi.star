# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A low-pass filter of passives that its rows turn, for testing them through
DRC, LVS and post-layout simulation: two resistors in series, R1 from in to mid
and R2 from mid to out, a mirrored pair (`mirrored`), each laid across, R1 turned 90 and R2
270, so that their ends on mid face each other at the axis; and a MIM capacitor
from out to the ground, C1, its width and its length unlike, turned a quarter,
so that Magic reads them swapped (layout/devices/turned.rs). `turned_rc_drawn` draws it
from a stick diagram, and `turned_rc_script` from a procedural layout."""

ports([inout("in"), inout("out"), ground("vss")])

resistor("R1", "poly_high", a = net("in"), b = net("mid"), body = net("vss"), l = p().r_length)
resistor("R2", "poly_high", a = net("out"), b = net("mid"), body = net("vss"), l = p().r_length)
capacitor("C1", "mim", a = net("out"), b = net("vss"), w = p().c_width, l = p().c_length)

intents([mirrored(part("R1"), part("R2"))])
