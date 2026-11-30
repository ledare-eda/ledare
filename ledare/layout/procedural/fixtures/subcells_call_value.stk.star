# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell called with a dict, which is no plain value.
"""

def tail(nets):
    """M0 over its tap.

    Args:
      nets: its nets.
    """
    place_rows([row("tail", "M0", sd = "up"), rail("ground", nets["vss"])])

def layout():
    """The tail's call."""
    place_rows([cells("tails", subcell(tail, {"vss": "vss"}))])
