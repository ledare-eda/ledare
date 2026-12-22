# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent legitimately leaving a child output with `can_leave_open = True` open via `no_connect()`."""

ports([inp("a"), supply("vdd"), ground("vss")])

instance("X1", child("buf"), a = net("a"), y = no_connect("open_y"), vdd = net("vdd"), vss = net("vss"))
