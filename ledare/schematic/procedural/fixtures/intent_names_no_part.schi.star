# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intents that name no part of the module, of each kind that names parts."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
nmos("MN", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
intents([
    symmetric(part("MP"), part("XQ")),
    aging_critical(part("M3")),
    mirrored(part("MN"), part("MQ")),
    forward_biased(term("M4.d"), why = "b swings above its supply"),
    common_centroid([part("MP"), part("MN"), part("M5")]),
    dummy_switch(part("MD"), switch = part("MS"), node = net("b"), ratio = (1, 2)),
])
