# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic of a block that places the block drawn from its
procedural layout, `drawn`, as `placing` does, but leaves the child's pin
`outn` open with `no_connect()`, on a net of its own, `XA.outn`, that the
parent draws nothing of. The flat extraction names that net at the child's
pin (decisions/signoff.md, "A parent's net that the parent's cell doesn't
label is named at its blocks' pins on it"), so the symmetry and post-layout
checks, which read the extraction's names, run. The instance is XA, as a net
of an X1 would begin with a name that the extraction gives a device. Its
layout is its stick diagram, open_pin.stk, placing's with the instance
renamed."""

ports([inp("in"), inout("out"), ground("vss")])

instance("XA", child("drawn"), inp = net("in"), inn = net("in"), outp = net("out"), outn = no_connect(), vss = net("vss"))
