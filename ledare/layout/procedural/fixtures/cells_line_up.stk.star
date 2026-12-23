# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The DAC's arrays lined up under its comparator's inputs, its rows apart.

The comparator, XC, stands above the arrays' mirrored row, XP mirrored
left of the axis and XN right of it, as in cells_dac.stk.star; but a
line-up, which joins nothing, moves the arrays' left half, and the right
half with it, so that the middle of XP's top plate's pin stands at the
middle of the comparator's input of its net, and the rows stack by the
rules between their shapes, their gap unpinned, as any two rows do.
"""

def layout():
    """The rows of cells and the line-up."""
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    line_up(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    place_rows([comparator, arrays])
