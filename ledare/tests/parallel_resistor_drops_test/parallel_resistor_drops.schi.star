# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A matched NMOS pair M1/M2 sharing an internal source net `tail` loaded by
two parallel poly_high resistors of different lengths (X1 short, X2 long)."""

ports([
    inout("out1"),
    inout("out2"),
    inp("g"),
    ground("vss"),
])

unit = dict(w = p().w, l = p().l)
nmos("M1", "core", d = "out1", g = "g", s = "tail", b = "vss", **unit)
nmos("M2", "core", d = "out2", g = "g", s = "tail", b = "vss", **unit)

instance("X1", child("short_res"), a = "tail", b = "vss", vss = "vss")
instance("X2", child("long_res"), a = "tail", b = "vss", vss = "vss")

intents([wiring_drop_match(["M1", "M2"])])
