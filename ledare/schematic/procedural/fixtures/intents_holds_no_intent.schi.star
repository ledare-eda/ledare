# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`intents` holding what is no intent: a list of intents in the list, not
added to it."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
nmos("MN", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
matched = [minimal_match(["MP", "MN"])]
intents([symmetric("MP", "MN"), matched])
