# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked parent schematic with two grouped buffers for nested private subcell tests."""

ports([
    inp("a_l"),
    out("y_l"),
    inp("a_r"),
    out("y_r"),
    supply("vdd"),
    ground("vss"),
])

instance("XB1", child("buf"), a = net("a_l"), y = net("y_l"), vdd = net("vdd"), vss = net("vss"))
instance("XB2", child("buf"), a = net("a_r"), y = net("y_r"), vdd = net("vdd"), vss = net("vss"))
