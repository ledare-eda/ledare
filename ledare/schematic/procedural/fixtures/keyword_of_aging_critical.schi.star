# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A keyword of `aging_critical`, which takes none."""

ports([inp("a"), out("b"), ground("vss")])
nmos("M1", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
intents([aging_critical("M1", stress = "hci")])
