# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A group of a property that the finish doesn't know, as the host never writes."""

ports([inout("a"), inout("b")])

capacitor("C1", "mim", a = net("a"), b = net("b"), w = 6000, l = 6000)
capacitor("C2", "mim", a = net("a"), b = net("b"), w = 6000, l = 6000)

intents([centroid(["C1", "C2"])])
