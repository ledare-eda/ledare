# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The checks of what sign-off checks that a block's own layout or circuit
can break, the hazards of a PDK descriptor's catalogue (`Signoff` in
ledare/pdk/signoff.proto), each a pure function of what Ledare already
has, and the catalogue's hazards as a descriptor answers them
(`catalogue`); see docs/proposals/done/signoff.md, "The generic checks".
The checks and their report are the sign-off program's (signoff/program),
which measuring.py runs.
"""
