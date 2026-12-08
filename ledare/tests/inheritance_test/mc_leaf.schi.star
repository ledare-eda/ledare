# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Matched NMOS pair leaf for gf180mcuD matched_cuts inheritance, deck
reconciliation, and 3-level worsening tests."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

unit = dict(w = p().w, l = p().l, fingers = 1)
nmos("M1", "core", d = "d1", g = "g", s = "s", b = "s", **unit)
nmos("M2", "core", d = "d2", g = "g", s = "s", b = "s", **unit)

intents([symmetric("M1", "M2"), minimal_match(["M1", "M2"])])
