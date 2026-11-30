# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A script whose program is named otherwise than `layout`, which the host
refuses once the top level has run, saying what to write."""

def draw():
    place_rows([row("pair", "M1 M2", sd = "up")])
