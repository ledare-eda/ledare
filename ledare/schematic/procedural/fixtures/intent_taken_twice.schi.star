# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An intent that `intents` holds twice, which fails at the call of
`intents`."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
nmos("MN", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
mirror = symmetric(part("MP"), part("MN"))
intents([mirror, minimal_match([part("MP"), part("MN")]), mirror])
