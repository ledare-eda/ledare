# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A program that takes a parameter, which the host refuses: it calls
`layout()` with none, and the script reads the variant's by `p()`."""

def layout(units):
    place_rows([row("pair", "M1 M2", sd = "up", dummies = units)])
