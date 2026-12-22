# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type annotation, which the dialect leaves out."""

def unit(name: str):
    capacitor(name, "mim", a = net("a"), b = net("b"), w = 5000, l = 5000)
