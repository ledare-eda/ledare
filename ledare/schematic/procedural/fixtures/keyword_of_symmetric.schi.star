# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A keyword of `symmetric`, which takes none."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
nmos("MN", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
intents([symmetric(part("MP"), part("MN"), axis = "vertical")])
