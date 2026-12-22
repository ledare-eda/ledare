# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A differential pair with resistor loads: every kind of device, and the presets and pairs that name them."""

ports([
    inp("inp"),
    inp("inn"),
    out("outp"),
    out("outn"),
    bias("bias"),
    supply("vdd"),
    ground("vss"),
])

nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("tail"), b = net("vss"), w = 2000, l = 500)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("tail"), b = net("vss"), w = 2000, l = 500)
nmos("M3", "core", d = net("tail"), g = net("bias"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
pmos("M4", "thick_oxide", d = net("bias"), g = net("bias"), s = net("vdd"), b = net("vdd"), w = 1000, l = 1000, multiplier = 2)
resistor("R1", "poly_high", a = net("vdd"), b = net("outn"), body = net("vss"), l = 4000)
resistor("R2", "poly_high", a = net("vdd"), b = net("outp"), body = net("vss"), l = 4000)
capacitor("C1", "mim", a = net("outp"), b = net("outn"), w = 6000, l = 6000)
diode("D1", "ndiode", a = net("vss"), c = net("bias"), w = 1000, l = 1000)

intents([
    precise_match([part("M1"), part("M2")], without = ["end_dummies"]),
    moderate_match([part("R1"), part("R2")], electrical = []),
    symmetric(part("M1"), part("M2")),
    symmetric(part("R1"), part("R2")),
    parasitic_symmetry(nets = [net("outp"), net("outn")], capacitance = True, resistance = True),
    sensitive(net("tail")),
    common_centroid([part("M1"), part("M2")]),
])
