# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A word that declares, called at the top level through a helper of the
script's, which the host refuses at its call, naming `layout()`, though
the program would place the row."""

def _pair():
    return row("pair", "M1 M2", sd = "up")

PAIR = _pair()

def layout():
    place_rows([PAIR])
