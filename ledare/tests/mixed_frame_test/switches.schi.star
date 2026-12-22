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

nmos("T1", "thick_oxide", d = net("y1"), g = net("clk1"), s = net("a1"), b = net("vss"), w = 1000, l = 700)
nmos("TD1", "thick_oxide", d = net("y1"), g = net("clkb1"), s = net("y1"), b = net("vss"), w = 500, l = 700)
nmos("M1", "core", d = net("y2"), g = net("clk2"), s = net("a2"), b = net("vss"), w = 1000, l = 280)
nmos("MD1", "core", d = net("y2"), g = net("clkb2"), s = net("y2"), b = net("vss"), w = 500, l = 280)
