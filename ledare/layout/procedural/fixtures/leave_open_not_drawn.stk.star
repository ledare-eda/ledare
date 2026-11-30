# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `leave_open` of a layer that the PDK doesn't draw."""

def layout():
    leave_open("m4", "m9", why = "a layer that the PDK doesn't draw")
