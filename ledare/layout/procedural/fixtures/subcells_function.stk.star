# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a cell given a function of the script's own in place of its call.
"""

def tail():
    """M0 over its tap."""
    place_rows([row("tail", "M0", sd = "up"), rail("ground", net("vss"))])

def layout():
    """A row of the function itself."""
    place_rows([cell("tails", tail)])
