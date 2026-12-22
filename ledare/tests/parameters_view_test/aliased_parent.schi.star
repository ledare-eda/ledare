# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Fixture parent whose script places a drawn child via an alias without _schematic_views."""

leaf = child("leaf")

ports([inp("vin"), out("vout"), ground("vss")])

instance("X1", leaf, vin = net("vin"), vout = net("vout"), vss = net("vss"))
