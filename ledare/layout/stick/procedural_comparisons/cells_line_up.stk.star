# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' fixtures' DAC's rows of cells lined up, as cells_line_up.stk states them.

Its arrays above its comparator, their gap unpinned, each array's top
plate's pin lined up with the comparator's input of its net, which joins
nothing; and every pin of the rows' cells declared in the block's authored
interface, matching cells_line_up.stk.
"""

def layout():
    """The rows of cells, their line-ups and their interface.

    Returns:
      The checked physical interface.
    """
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    comparator = cell("comparator", part("XC"))
    line_up(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    line_up(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
    place_rows([arrays, comparator])
    [arr_topn] = contacts(arrays, net("topn"))
    [comp_topn] = contacts(comparator, net("topn"))
    [arr_topp] = contacts(arrays, net("topp"))
    [comp_topp] = contacts(comparator, net("topp"))
    [comp_vdd] = contacts(comparator, net("vdd"))
    [left_vss, right_vss] = contacts(arrays, net("vss"))
    [comp_vss] = contacts(comparator, net("vss"))
    return interface(
        exports = [
            expose(port("topn"), sites = {"array": arr_topn, "comparator": comp_topn}),
            expose(port("topp"), sites = {"array": arr_topp, "comparator": comp_topp}),
            expose(port("vdd"), comp_vdd),
            expose(port("vss"), sites = {"comparator": comp_vss, "left": left_vss, "right": right_vss}),
        ],
        requires_from_parent = [
            connect(port("topn"), all_sites = True),
            connect(port("topp"), all_sites = True),
            connect(port("vss"), all_sites = True),
        ],
    )
