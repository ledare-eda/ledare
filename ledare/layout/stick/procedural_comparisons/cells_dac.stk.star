# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' fixtures' DAC's rows of cells, as cells_dac.stk states them.

Its comparator above its arrays, abutting, each array's top plate's pin
meeting the comparator's input of its net; the arrays' fill exclusions
merged; and every pin of the rows' cells declared in the block's authored
interface, matching cells_dac.stk.
"""

def layout():
    """The rows of cells, their meets, their fill's exclusion and their interface.

    Returns:
      The checked physical interface.
    """
    comparator = cell("comparator", part("XC"))
    arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
    meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
    meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
    exclude_fill(arrays, why = "the arrays' areas, merged over the gap between them")
    place_rows(
        [comparator, arrays],
        gaps = [exact_gap(comparator, arrays, 0)],
    )
    [comp_topn] = contacts(comparator, net("topn"))
    [arr_topn] = contacts(arrays, net("topn"))
    [comp_topp] = contacts(comparator, net("topp"))
    [arr_topp] = contacts(arrays, net("topp"))
    [comp_vdd] = contacts(comparator, net("vdd"))
    [comp_vss] = contacts(comparator, net("vss"))
    [left_vss, right_vss] = contacts(arrays, net("vss"))
    return interface(
        exports = [
            expose(port("topn"), sites = {"array": arr_topn, "comparator": comp_topn}),
            expose(port("topp"), sites = {"array": arr_topp, "comparator": comp_topp}),
            expose(port("vdd"), comp_vdd),
            expose(port("vss"), sites = {"comparator": comp_vss, "left": left_vss, "right": right_vss}),
        ],
        requires_from_parent = [
            connect(port("topn"), any_of = ["comparator", "array"]),
            connect(port("topp"), any_of = ["comparator", "array"]),
            connect(port("vss"), all_sites = True),
        ],
    )
