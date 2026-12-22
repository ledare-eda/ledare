# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Intents that their words give and no `intents` takes, which fail at
their words' calls after the run: a function's whose list is left, and one
at the top level where the script calls no `intents`."""

def mirrored(a, b):
    return [symmetric(a, b)]

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
nmos("MN", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
mirrored(part("MP"), part("MN"))
minimal_match([part("MP"), part("MN")])
