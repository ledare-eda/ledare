# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A net that is no port on one connection, a mistyped `top`, stated by a function
of the script's: its error names the nearest of the module's nets."""

ports([out("top"), inp("b0"), inp("b1"), inp("b2"), inp("b3")])

def bit(k):
    capacitor("C%d" % k, "mim", a = net("top" if k != 3 else "tpo"), b = net("b%d" % k), w = 5000, l = 5000)

bit(0)
bit(1)
bit(2)
bit(3)
