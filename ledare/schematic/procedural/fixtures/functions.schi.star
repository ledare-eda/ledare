# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Declarations in functions of the script's, and intents that they give:
each at its call, and the calls that made it after `via`, the innermost
first."""

def unit(name, a, b):
    capacitor(name, "mim", a = net(a), b = net(b), w = 5000, l = 5000)

def pair(prefix):
    unit(prefix + "P", "top", "bp")
    unit(prefix + "N", "top", "bn")

def nested():
    pair("D")

ports([out("top"), inp("bp"), inp("bn")])

pair("C")
nested()
match = lambda members: precise_match(members)

def mirrored(prefixes):
    return [symmetric(part(prefix + "P"), part(prefix + "N")) for prefix in prefixes]

intents([match([part("CP"), part("CN"), part("DP"), part("DN")])] + mirrored(["C", "D"]))
