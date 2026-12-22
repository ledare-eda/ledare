# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An 8-bit binary-weighted MIM capacitor array with one capacitor per bit
(C0..C7 of 1..128 units and a dummy LSB CD of 1 unit, 256 units total, each
5 um square on gf180mcuD): drawn in one layout whose 16 rows are split into
four fill-exclusion statements so each merged exclusion stays under DE.3's
15,000 um^2 while the matching test still measures the whole 9-member group at
the precise level."""

ports([
    inout("top"),
    inout("b0"),
    inout("b1"),
    inout("b2"),
    inout("b3"),
    inout("b4"),
    inout("b5"),
    inout("b6"),
    inout("b7"),
    inout("bd"),
    ground("vss", no_connect = True),
])

unit = dict(l = p().unit_length, w = p().unit_width)
for k in range(8):
    capacitor("C%d" % k, "mim", a = net("top"), b = net("b%d" % k), multiplier = 1 << k, **unit)
capacitor("CD", "mim", a = net("top"), b = net("bd"), multiplier = 1, **unit)

intents([precise_match([part("C%d" % k) for k in range(8)] + [part("CD")])])
