# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair, drawn from its stick diagram, assisted_pair.stk, for the
inspection's tests on what the drawing program drew (inspection_test.py) and
its example (inspection_example.py): two NMOS of one size, M1 and M2, gates
ina and inb, drains outa and outb, their sources and bulks vss, a symmetric
pair whose parasitics are mirrored."""

ports([inp("ina"), inp("inb"), out("outa"), out("outb"), ground("vss")])

nmos("M1", "core", d = net("outa"), g = net("ina"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
nmos("M2", "core", d = net("outb"), g = net("inb"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)

intents([symmetric(part("M1"), part("M2")), parasitic_symmetry()])
