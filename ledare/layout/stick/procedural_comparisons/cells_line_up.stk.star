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
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    comparator = cells("comparator", "XC")
    line_up(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    line_up(contact_set("comparator", "topn"), contact_set(right("arrays"), "topn"))
    place_rows([arrays, comparator])
    [arr_topn] = contacts("arrays", "topn")
    [comp_topn] = contacts("comparator", "topn")
    [arr_topp] = contacts("arrays", "topp")
    [comp_topp] = contacts("comparator", "topp")
    [comp_vdd] = contacts("comparator", "vdd")
    [left_vss, right_vss] = contacts("arrays", "vss")
    [comp_vss] = contacts("comparator", "vss")
    return interface(
        ports = [
            port("topn", sites = {"array": arr_topn, "comparator": comp_topn}),
            port("topp", sites = {"array": arr_topp, "comparator": comp_topp}),
            port("vdd", comp_vdd),
            port("vss", sites = {"comparator": comp_vss, "left": left_vss, "right": right_vss}),
        ],
        requires_from_parent = [
            connect("topn", all_sites = True),
            connect("topp", all_sites = True),
            connect("vss", all_sites = True),
        ],
    )
