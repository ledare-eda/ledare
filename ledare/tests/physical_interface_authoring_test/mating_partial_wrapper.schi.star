# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One-instance wrapper schematic forwarding a partial-column checked leaf."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

instance("X1", child("inv"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
