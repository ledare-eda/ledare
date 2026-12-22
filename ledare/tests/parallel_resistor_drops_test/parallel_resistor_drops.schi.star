# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A matched NMOS pair M1+M2 sharing an internal source net `tail` loaded by
two parallel poly_high resistors of different lengths (X1 short, X2 long)."""

ports([
    inout("out1"),
    inout("out2"),
    inp("g"),
    ground("vss"),
])

unit = dict(w = p().w, l = p().l)
nmos("M1", "core", d = net("out1"), g = net("g"), s = net("tail"), b = net("vss"), **unit)
nmos("M2", "core", d = net("out2"), g = net("g"), s = net("tail"), b = net("vss"), **unit)

instance("X1", child("short_res"), a = net("tail"), b = net("vss"), vss = net("vss"))
instance("X2", child("long_res"), a = net("tail"), b = net("vss"), vss = net("vss"))

intents([wiring_drop_match([part("M1"), part("M2")])])
