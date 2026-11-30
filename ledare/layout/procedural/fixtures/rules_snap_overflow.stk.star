# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A length that snaps past 64 bits."""

def layout():
    rules().snap_up(9223372036854775807)
