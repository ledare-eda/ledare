# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""cut_paired's circuit without `parasitic_symmetry()`, drawn from
cut_paired_nested.stk, its subcells one level deeper and mirrored by their
placer, one of them of a box asymmetric about its axis, which would make its
parasitics differ (stick_format.md, "Its depth"). As cut_paired, drawn from
cut_paired.stk, cut between its rows across its axis into two subcells
(stick_format.md, "Subcells"; proposals/done/stick_hierarchy.md, "Symmetry
across a cut"), as the double tail would be cut into an input stage and a
latch: `pair`, the input pair M1 and M2 about M0, their tail, clocked by clk;
and `load`, M3 and M4, biased by bias. Each subcell draws its pairs about its
own axis, at its x = 0, and stands alone in its row of cells with that axis on
the frame's. outn and outp cross both cuts, at pins that are each other's
images; vss too, at two pins of each subcell's that are each other's images,
both joined; clk and bias each at one pin on the axis. A fixture of the cut's
symmetry, which simulates nothing: its loads are biased NMOS, so that no well
or net crosses the axis inside a subcell. The input pair asks for the same
metal too, which the block's own layout states by equal coverage, though
`pair` draws the pair inside `both`, two levels down (stick_format.md, "Same
metal"). It has no layout code of its own."""

ports([
    inp("inp"),
    inp("inn"),
    clock("clk"),
    bias("bias"),
    out("outp"),
    out("outn"),
    ground("vss"),
])

unit = dict(w = p().w, l = p().l, fingers = 2)
nmos("M0", "core", d = net("tail"), g = net("clk"), s = net("vss"), b = net("vss"), **unit)
nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("tail"), b = net("vss"), **unit)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("tail"), b = net("vss"), **unit)
nmos("M3", "core", d = net("outn"), g = net("bias"), s = net("vss"), b = net("vss"), **unit)
nmos("M4", "core", d = net("outp"), g = net("bias"), s = net("vss"), b = net("vss"), **unit)

intents([
    symmetric(part("M1"), part("M2")),
    symmetric(part("M3"), part("M4")),
    minimal_match([part("M1"), part("M2")]),
    equal_metal_coverage([part("M1"), part("M2")]),
    minimal_match([part("M3"), part("M4")]),
])
