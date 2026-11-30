# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row's sources and drains face up or down, which the rows' crate
checks."""

def layout():
    row("pair", "M1 M2", sd = "left")
