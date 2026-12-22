# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`intents` holding what is no intent: a list of intents in the list, not
added to it."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
nmos("MN", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
matched = [minimal_match([part("MP"), part("MN")])]
intents([symmetric(part("MP"), part("MN")), matched])
