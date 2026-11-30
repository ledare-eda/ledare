# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An intent that `intents` holds twice, which fails at the call of
`intents`."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
nmos("MN", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
mirror = symmetric("MP", "MN")
intents([mirror, minimal_match(["MP", "MN"]), mirror])
