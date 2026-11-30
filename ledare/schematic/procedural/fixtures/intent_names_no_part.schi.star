# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intents that name no part of the module, of each kind that names parts."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
nmos("MN", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
intents([
    symmetric("MP", "XQ"),
    aging_critical("M3"),
    mirrored("MN", "MQ"),
    forward_biased("M4", "d", why = "b swings above its supply"),
    common_centroid(["MP", "MN", "M5"]),
    dummy_switch("MD", switch = "MS", node = "b", ratio = (1, 2)),
])
