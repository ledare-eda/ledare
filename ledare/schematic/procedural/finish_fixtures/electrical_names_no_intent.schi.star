# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A preset's `electrical` that names no electrical intent."""

ports([inout("a"), inout("b")])

capacitor("C1", "mim", a = "a", b = "b", w = 6000, l = 6000)
capacitor("C2", "mim", a = "a", b = "b", w = 6000, l = 6000)

intents([moderate_match(["C1", "C2"], electrical = ["wiring_drop_match", "drop"])])
