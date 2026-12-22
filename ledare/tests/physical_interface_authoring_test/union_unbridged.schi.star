# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single-child wrapper attempting to union two adjacent child sites without an external join."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

instance("X1", child("buf"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
