# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Matched NMOS pair leaf for gf180mcuD matched_cuts inheritance, deck
reconciliation, and 3-level worsening tests."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

unit = dict(w = p().w, l = p().l, fingers = 1)
nmos("M1", "core", d = net("d1"), g = net("g"), s = net("s"), b = net("s"), **unit)
nmos("M2", "core", d = net("d2"), g = net("g"), s = net("s"), b = net("s"), **unit)

intents([symmetric(part("M1"), part("M2")), minimal_match([part("M1"), part("M2")])])
