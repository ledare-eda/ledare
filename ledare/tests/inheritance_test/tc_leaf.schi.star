# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Wide PMOS leaf for tap_contacts inheritance: wide enough on gf180mcuD to
fall short of 3 % tap contact area in its n-well AND to receive m4/m5 fill
squares so a parent's m4 routing prunes its fill (`SignoffReport.removed_fill`)."""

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
