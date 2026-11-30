# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A program bound as a lambda of a function named otherwise, which the host
refuses at the binding: the program is the module's own `def layout():`."""

def draw():
    place_rows([row("pair", "M1 M2", sd = "up")])

layout = lambda: draw()
