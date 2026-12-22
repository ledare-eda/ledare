# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A `core` and a `thick_oxide` NMOS of gf180mcuD's in parallel, MC and MT, of
one width and length, which nothing but their class tells apart."""

ports([inp("g"), inout("y"), ground("vss")])

for name, device_class in (("MC", "core"), ("MT", "thick_oxide")):
    nmos(name, device_class, d = net("y"), g = net("g"), s = net("vss"), b = net("vss"), w = 4000, l = 700, fingers = 2)
