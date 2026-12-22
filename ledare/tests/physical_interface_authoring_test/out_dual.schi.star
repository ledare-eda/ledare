# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parallel dual-output inverter stage exposing two required sites on `y`."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

instance("X1", child("inv"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
instance("X2", child("inv"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
