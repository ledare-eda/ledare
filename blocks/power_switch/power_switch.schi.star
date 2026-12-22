# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A power switch: a PMOS header between a supply and the domain that it
powers."""

ports([
    inp("sleep"),
    supply("vdd"),
    supply("vvdd"),
    # No pin is on vss: the switch's bulk is its n-well, on vdd, and the
    # layout ties the substrate around it to vss with a tap.
    ground("vss", no_connect = True),
])

symbol(box(
    left = [port("sleep")],
    right = [port("vvdd")],
    top = [port("vdd")],
    bottom = [port("vss")],
    size = (8, 6),
    label = "PSW",
))

# On while sleep is low: the domain's supply, vvdd, is then vdd, less the
# drop across the switch and its wiring.
pmos("MP", "core", d = net("vvdd"), g = net("sleep"), s = net("vdd"), b = net("vdd"), size = p().header)

intents([
    # MP conducts the domain's current in its linear region, and its drop
    # is the spec's limit: "It is at most 1 % of the supply at every
    # condition" (README.md, "Spec"), so its use needs its linear-region
    # drive current to stay as it is over its life (GF180MCU's 14.1.4.1 b).
    # It is at its class's least length on gf180mcuD; on sky130A it is
    # longer, which the hot carrier check doesn't hold.
    aging_critical(part("MP")),
])
