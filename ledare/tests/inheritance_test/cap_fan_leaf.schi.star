# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leaf for mos_capacitor_area (under matching estimate_override) and
speed_critical_fanout inheritance:
- MC1 is wired as a MOS capacitor (d == s == vss != g_cap) of 2.0 um^2 (> 1.0 um^2
  override);
- internal net `clk` (driven by M_DRV from port `clk_in`) is stated speed-critical
  and drives 11 MOSFET gates MF1..MF11 (> 10 devices on gf180mcuD)."""

ports([ground("vss"), inout("d"), inp("g_cap"), inp("clk_in")])

nmos("MC1", "core", d = "vss", g = "g_cap", s = "vss", b = "vss", w = p().cap_w, l = p().cap_l, fingers = 1)
nmos("M_DRV", "core", d = "clk", g = "clk_in", s = "vss", b = "vss", w = p().gate_w, l = p().gate_l, fingers = 1)
for k in range(1, 12):
    src = "vss" if k == 1 else "n%d" % (k - 1)
    drn = "d" if k == 11 else "n%d" % k
    nmos("MF%d" % k, "core", d = drn, g = "clk", s = src, b = "vss", w = p().gate_w, l = p().gate_l, fingers = 1)

intents([
    speed_critical("clk"),
])
