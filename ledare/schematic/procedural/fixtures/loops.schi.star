# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Declarations in a `for`, an `if` and a comprehension, and intents that a
comprehension makes: each at its call, which no function of the script's
makes."""

bits = ["%d" % k for k in range(p().count)]

ports([out("top")] + [inp("b" + bit) for bit in bits] + [inp("bd"), ground("vss")])

for k, bit in enumerate(bits):
    capacitor("C" + bit, "mim", a = net("top"), b = net("b" + bit), w = 5000, l = 5000, multiplier = 1 << k)

if p().flag:
    capacitor("CD", "mim", a = net("top"), b = net("bd"), w = 5000, l = 5000)
else:
    fail("p().flag is unset")

[resistor("R%d" % k, "poly_high", a = net("top"), b = net("bd"), body = net("vss"), l = 2000 * (k + 1)) for k in range(4)]

intents([precise_match([part("C" + bit) for bit in bits] + [part("CD")])] + [symmetric(part("R%d" % k), part("R%d" % (k + 1))) for k in range(0, 4, 2)])
