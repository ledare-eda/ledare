# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A keyword of `symmetric`, which takes none."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
nmos("MN", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
intents([symmetric("MP", "MN", axis = "vertical")])
