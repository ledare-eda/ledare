# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The header's gate loads the inverter on an internal net."""

ports([inp("wake"), supply("vdd"), supply("vvdd"), ground("vss")])

instance("XINV", child("controller"), a = net("wake"), y = net("sleep"), vdd = net("vdd"), vss = net("vss"))
instance("XHEADER", child("header"), sleep = net("sleep"), vdd = net("vdd"), vvdd = net("vvdd"), vss = net("vss"))
