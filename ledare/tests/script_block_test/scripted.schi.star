# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A fixture of Ledare's, a block whose schematic is a script: a chain of
`units` resistors from vin to out, their bodies on vss, matched."""

ports([inp("vin"), out("out"), ground("vss")])

nodes = ["vin"] + ["n%d" % k for k in range(1, p().units)] + ["out"]
chain = ["R%d" % k for k in range(p().units)]
for k, name in enumerate(chain):
    resistor(name, "poly_high", a = net(nodes[k]), b = net(nodes[k + 1]), body = net("vss"), l = p().length)

intents([moderate_match([part(name) for name in chain])])
