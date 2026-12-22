# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A script-defined resistor block for testing undrawn children in the schematic view."""

ports([
    port_group("io", [inp("vin"), out("vout")]),
    ground("vss"),
])

symbol(box(
    left = [port("vin")],
    right = [port("vout")],
    bottom = [port("vss")],
    size = (6, 4),
    label = "SCR",
))

resistor("R1", "poly_high", a = net("vin"), b = net("vout"), body = net("vss"), l = p().length)
