# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A script that passes the host's bound on its steps by fewer than 1,000,
which only the check at the run's end finds: its error replaces the run's
own, the `fail` at its end."""

for k in range(1000500):
    pass

fail("the run reached its end")
