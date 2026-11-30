# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A loop that passes the host's bound on a script's steps, which the check
every 1,000 steps stops."""

total = 0
for k in range(10000000):
    total += k
