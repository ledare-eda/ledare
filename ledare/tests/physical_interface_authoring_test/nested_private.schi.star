# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checked parent schematic with two grouped buffers for nested private subcell tests."""

ports([
    inp("a_l"),
    out("y_l"),
    inp("a_r"),
    out("y_r"),
    supply("vdd", edge = "left"),
    ground("vss"),
])

instance("XB1", child("buf"), a = "a_l", y = "y_l", vdd = "vdd", vss = "vss")
instance("XB2", child("buf"), a = "a_r", y = "y_r", vdd = "vdd", vss = "vss")
