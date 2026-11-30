# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A layer that two calls of `leave_open` leave open."""

def layout():
    leave_open("m4", why = "a parent routes over it")
    leave_open("m5", "m4", why = "m4 a second time")
