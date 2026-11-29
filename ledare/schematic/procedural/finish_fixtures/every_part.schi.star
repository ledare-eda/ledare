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

nmos("M1", "core", d = "outn", g = "inp", s = "tail", b = "vss", w = 2000, l = 500)
nmos("M2", "core", d = "outp", g = "inn", s = "tail", b = "vss", w = 2000, l = 500)
nmos("M3", "core", d = "tail", g = "bias", s = "vss", b = "vss", w = 4000, l = 1000, fingers = 2)
pmos("M4", "thick_oxide", d = "bias", g = "bias", s = "vdd", b = "vdd", w = 1000, l = 1000, multiplier = 2)
resistor("R1", "poly_high", a = "vdd", b = "outn", body = "vss", l = 4000)
resistor("R2", "poly_high", a = "vdd", b = "outp", body = "vss", l = 4000)
capacitor("C1", "mim", a = "outp", b = "outn", w = 6000, l = 6000)
diode("D1", "ndiode", a = "vss", c = "bias", w = 1000, l = 1000)

intents([
    precise_match(["M1", "M2"], without = ["end_dummies"]),
    moderate_match(["R1", "R2"], electrical = []),
    symmetric("M1", "M2"),
    symmetric("R1", "R2"),
    parasitic_symmetry(nets = ["outp", "outn"], capacitance = True, resistance = True),
    sensitive("tail"),
    common_centroid(["M1", "M2"]),
])
