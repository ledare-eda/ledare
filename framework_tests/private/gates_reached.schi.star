# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of a joint (lowering.md, "The graph's things"): two
inverters side by side, of `a` and of `b`, each of a PMOS of four fingers
over an NMOS of two, as a latch's output stages, so that each inverter's two
gate straps stand apart across, which its procedural layout,
gates_reached.stk.star, joins on one via. Where its parameters mark it, its
outputs are stated resistance-critical, so that every device carries a
current of a critical net and its cuts, its gate strap's among them, are
drawn as a matched device's."""

ports([inp("a"), inp("b"), out("ya"), out("yb"), supply("vdd"), ground("vss")])

for side, gate, output in (("A", "a", "ya"), ("B", "b", "yb")):
    pmos("MP" + side, "core", d = net(output), g = net(gate), s = net("vdd"), b = net("vdd"), w = p().wp, l = p().lp, fingers = 4)
    nmos("MN" + side, "core", d = net(output), g = net(gate), s = net("vss"), b = net("vss"), w = p().wn, l = p().ln, fingers = 2)

if p().marked:
    intents([resistance_critical(net("ya")), resistance_critical(net("yb"))])
