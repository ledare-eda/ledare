# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two switches, each beside a dummy half its width on its drain: T1 and TD1
of gf180mcuD's 6 V devices (`thick_oxide`), M1 and MD1 of its 3.3 V ones
(`core`), each pair's shared region stepping between their widths
(stepped.stk)."""

ports([
    inout("a1"),
    inout("a2"),
    inout("y1"),
    inout("y2"),
    inp("clk1"),
    inp("clkb1"),
    inp("clk2"),
    inp("clkb2"),
    ground("vss"),
])

nmos("T1", "thick_oxide", d = "y1", g = "clk1", s = "a1", b = "vss", w = 1000, l = 700)
nmos("TD1", "thick_oxide", d = "y1", g = "clkb1", s = "y1", b = "vss", w = 500, l = 700)
nmos("M1", "core", d = "y2", g = "clk2", s = "a2", b = "vss", w = 1000, l = 280)
nmos("MD1", "core", d = "y2", g = "clkb2", s = "y2", b = "vss", w = 500, l = 280)
