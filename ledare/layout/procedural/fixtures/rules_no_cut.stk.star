# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""No cut joins m2 below to m1 above."""

def layout():
    rules().cut_between("m2", "m1")
