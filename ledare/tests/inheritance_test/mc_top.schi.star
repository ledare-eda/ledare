# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Top level placing mc_middle (X2) unchanged for 3-level inheritance tests."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

instance("X2", child("mid"), d1 = "d1", d2 = "d2", g = "g", s = "s")
