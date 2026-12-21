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
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "topp"))
    meet(contact_set("comparator", "topn"), contact_set(right("arrays"), "topn"))
    exclude_fill("arrays", why = "the arrays' areas, merged over the gap between them")
    place_rows(
        [comparator, arrays],
        gaps = [exact_gap("comparator", "arrays", 0)],
    )
    [comp_topn] = contacts("comparator", "topn")
    [arr_topn] = contacts("arrays", "topn")
    [comp_topp] = contacts("comparator", "topp")
    [arr_topp] = contacts("arrays", "topp")
    [comp_vdd] = contacts("comparator", "vdd")
    [comp_vss] = contacts("comparator", "vss")
    [left_vss, right_vss] = contacts("arrays", "vss")
    return interface(
        ports = [
            port("topn", sites = {"array": arr_topn, "comparator": comp_topn}),
            port("topp", sites = {"array": arr_topp, "comparator": comp_topp}),
            port("vdd", comp_vdd),
            port("vss", sites = {"comparator": comp_vss, "left": left_vss, "right": right_vss}),
        ],
        requires_from_parent = [
            connect("topn", any_of = ["comparator", "array"]),
            connect("topp", any_of = ["comparator", "array"]),
            connect("vss", all_sites = True),
        ],
    )
