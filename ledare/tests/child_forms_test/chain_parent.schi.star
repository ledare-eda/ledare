# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal 2-PDK layoutless parent placing `//ledare/tests/chain_fixture:chain`."""

ports([inp("a"), out("y"), ground("vss")])

instance("XC", child("chain"), a = net("a"), y = net("y"), vss = net("vss"))
