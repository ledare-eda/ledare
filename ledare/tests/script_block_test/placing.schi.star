# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A fixture of Ledare's, a block whose script places another's: `copies`
of the chain of :scripted in series, from vin to out, each port of the
chain on its net by the port's direction."""

scripted = child("scripted")
nodes = ["vin"] + ["n%d" % k for k in range(1, p().copies)] + ["out"]

ports([inp("vin"), out("out"), ground("vss")])

for k in range(p().copies):
    nets = {"inout": net("vss"), "input": net(nodes[k]), "output": net(nodes[k + 1])}
    instance("X%d" % k, scripted, **{port.name: nets[port.direction] for port in scripted.ports})
