# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of a block that places the block over a precise pair as X3.

X3, `over_precise_script`, in a row of cells, every pin of its passed
through as the block's. The script states the precise pair's group, X3's
X1's, by its members' paths two levels down as its parameters say.
"""

def layout():
    """X3's row of cells, its pins and the statement.

    Returns:
      The authored physical interface.
    """
    place_rows([cell("xo", part("X3"))])

    members = ["X3/X1/M1", "X3/X1/M2"]
    if p().statement == "waived":
        allow_unrelated_conductors([part(x) for x in members], why = "a fixture of a waiver two levels down")
    elif p().statement == "equal":
        same_metal([part(x) for x in members], coverage = "equal")
    return interface(
        exports = [forward(port("X3." + signal)) for signal in ["d1", "d2", "g", "s", "a", "n"]],
    )
