# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `leave_open` whose reason is blank."""

def layout():
    leave_open("m3", "m4", why = "  ")
