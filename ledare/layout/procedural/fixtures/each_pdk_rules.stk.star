# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What `pdk()` and `rules()` give on each PDK, the rows' `Tech`'s figures,
which `fail` shows."""

r = rules()
cut = r.cut_between("m1", "m2")
enclosure = r.enclosure("m1", cut.name)

def layout():
    fail("\n".join([
        "%s: grid %d" % (pdk(), r.grid),
        "m1: width %d, area %d, space %d, drawn space %d" % (
            r.width("m1"),
            r.area("m1"),
            r.space("m1"),
            r.drawn_space("m1"),
        ),
        "poly to diff: space %d, drawn space %d" % (
            r.space("poly", other = "diff"),
            r.drawn_space("poly", other = "diff"),
        ),
        "cut %s from %s to %s, %d nm, %d apart" % (cut.name, cut.below, cut.above, cut.size_nm, cut.space_nm),
        "m1 encloses it by %d, %d at its ends" % (enclosure.sides, enclosure.ends),
        "7 nm snapped: %d up, %d down" % (r.snap_up(7), r.snap_down(7)),
    ]))
