# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent block placing `:child`, used to test parent/child PDK identity."""

ports([inp("a"), out("y")])
place("U1", child("child"), a = "a", y = "y")
