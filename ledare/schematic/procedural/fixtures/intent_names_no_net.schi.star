# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intents that name no net of the module, of each kind that names nets."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = net("a"), b = net("b"), body = net("vss"), l = 2000)
intents([
    parasitic_symmetry(nets = [net("a"), net("c")], exclude_capacitances = [(net("b"), net("vdd"))]),
    sensitive(net("d")),
    aggressor(net("f")),
    speed_critical(net("clk")),
    resistance_critical(net("g")),
    dummy_switch(part("R1"), switch = part("R1"), node = net("e"), ratio = 1),
])
