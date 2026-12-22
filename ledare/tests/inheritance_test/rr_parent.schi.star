# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""sky130A parent placing `rr_leaf` mirrored as X1 for routing_over_resistors
inheritance."""

ports([inout("a"), inout("b"), inout("sig"), ground("vss")])

instance("X1", child("leaf"), a = net("a"), b = net("b"), sig = net("sig"), vss = net("vss"))
