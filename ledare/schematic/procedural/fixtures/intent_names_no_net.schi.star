# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intents that name no net of the module, of each kind that names nets."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = "a", b = "b", body = "vss", l = 2000)
intents([
    parasitic_symmetry(nets = ["a", "c"], exclude_capacitances = [("b", "vdd")]),
    sensitive("d"),
    aggressor("f"),
    speed_critical("clk"),
    resistance_critical("g"),
    dummy_switch("R1", switch = "R1", node = "e", ratio = 1),
])
