# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layers that the cell leaves open for what places it, by two calls,
each with its reason, as a stick diagram's `leave_open` states them."""

def layout():
    place_rows([
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])
    leave_open("m4", "m5", why = "a parent routes its supplies over the cell")
    leave_open("m3", why = "a parent's columns too")
