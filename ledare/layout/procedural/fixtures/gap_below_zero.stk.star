# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gap below 0 nm."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    least_gap(pair, tail, -5)
