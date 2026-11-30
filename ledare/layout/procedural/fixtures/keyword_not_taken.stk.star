# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A keyword that a row of transistors doesn't take."""

def layout():
    row("pair", "M1 M2", sd = "up", turned = ["M1"])
