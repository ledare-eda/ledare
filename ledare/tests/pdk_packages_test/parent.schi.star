# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent block placing `:child`, used to test parent/child PDK identity."""

ports([inp("a"), out("y")])
instance("U1", child("child"), a = net("a"), y = net("y"))
