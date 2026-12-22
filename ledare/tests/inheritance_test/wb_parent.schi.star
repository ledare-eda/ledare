# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent placing wb_child (X1) and feeding X1's `vdd` port from a non-supply
port `bias_node`, so X1:MP_INT stays inherited (internal net) while X1:MP_PORT
becomes parent-owned (port-fed non-supply)."""

ports([inout("bias_node"), ground("vss"), inout("d"), inp("g")])

instance("X1", child("wb"), vdd = net("bias_node"), vss = net("vss"), d = net("d"), g = net("g"))
