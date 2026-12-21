# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The header's gate loads the inverter on an internal net."""

ports([inp("wake"), supply("vdd"), supply("vvdd"), ground("vss")])

instance("XINV", child("controller"), a = "wake", y = "sleep", vdd = "vdd", vss = "vss")
instance("XHEADER", child("header"), sleep = "sleep", vdd = "vdd", vvdd = "vvdd", vss = "vss")
