# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent placing `cap_fan_leaf` as X1 with no MOS capacitors or speed-critical
nets of its own, inheriting both `MOS capacitors` and `X1/clk`."""

ports([ground("vss"), inout("d"), inp("g_cap"), inp("clk_in")])

instance("X1", child("leaf"), vss = net("vss"), d = net("d"), g_cap = net("g_cap"), clk_in = net("clk_in"))
