# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A layer that one `leave_open` names twice."""

def layout():
    leave_open("m3", "m3", why = "a layer named twice in one call")
