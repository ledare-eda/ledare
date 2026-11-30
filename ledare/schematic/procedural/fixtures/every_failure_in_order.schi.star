# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Failures after the run, each reported, in the order of the text."""

intents([symmetric("R1", "R9")])

ports([inp("a"), out("b"), ground("vss"), supply("vdd")])
spare = out("spare")

resistor("R1", "poly_high", a = "a", b = "bb", body = "vss", l = 2000)
resistor("R2", "poly_high", a = "a", b = "b", body = "vs", l = 2000)
