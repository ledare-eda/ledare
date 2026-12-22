# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Wide PMOS leaf for package-deck guideline inheritance (`DMF.1_Metal4` on
gf180mcuD): wide enough to receive m4 fill squares so a parent routing m4
tracks over it genuinely triggers `SignoffReport.removed_fill`."""

ports([supply("vdd"), inout("d"), inp("g")])

pmos(
    "MP1",
    "core",
    d = net("d"),
    g = net("g"),
    s = net("vdd"),
    b = net("vdd"),
    w = p().w,
    l = p().l,
    fingers = p().fingers,
)
