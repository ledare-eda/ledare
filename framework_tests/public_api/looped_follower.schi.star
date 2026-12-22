# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's core, 20 um wide and 1 um long, as a source
follower: its gate g, its source out and its drain on vdd. Its bench closes
a loop around it through its gate, which a BrokenLoopGain breaks there.
Its spec is looped_follower.spec."""

ports([inp("g"), out("out"), supply("vdd"), ground("vss")])

nmos("M1", "core", d = net("vdd"), g = net("g"), s = net("out"), b = net("vss"), w = 20000, l = 1000)
