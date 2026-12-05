# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tolerances to which ngspice converges each analysis of Ledare's
decks: the options that the deck compiler's commands select
(ledare/toolbox/ngspice/compile/tolerances.rs), and what the checks that hold a
simulated value to a figure, and their tests, read of them, in a module of
its own, so that the tests, which read the reports alone, load neither the
deck compiler nor ngspice (decisions/signoff.md, "No action's program
contains a test's judging code"). decks_test.py, of
ledare/spec/measurements/framework, holds the options to the decks."""

from __future__ import annotations

import re

# The relative tolerance of each analysis (ngspice's reltol), which ngspice
# keeps across analyses, so that each selects its own: 1e-6 for `Op` and
# `Dc`, whose figures may be differences of microvolts, where KLU at
# ngspice's default stops short of SPARSE's accuracy; the default, 1e-3, for
# AC and transient analyses, their own operating points included, at which
# KLU gives SPARSE's results, and which also bounds a transient's error per
# step (decisions/netlists_and_simulation.md).
STATIC_RELTOL_OPTION = "option reltol=1e-6"
DEFAULT_RELTOL_OPTION = "option reltol=1e-3"


def reltol(option: str) -> float:
    """The relative tolerance that `option`, "option reltol=<value>", sets,
    and nothing else. Raises ValueError for any other option."""
    found = re.fullmatch(r"option reltol=(\S+)", option)
    if found is None:
        raise ValueError(f"{option!r} isn't an option that sets reltol alone")
    return float(found.group(1))


# The `Op`'s and `Dc`'s tolerance, as a number, read from the option that
# their commands say, so that a change of it moves it: for a check that
# holds a node's voltage at an operating point to a figure, which a node
# that ngspice puts at the figure exactly may pass by as much
# (ledare/signoff/voltages/voltages.py).
STATIC_RELTOL = reltol(STATIC_RELTOL_OPTION)
# A transient's, alike, from the option that a transient's command says: for
# the same check's activities, whose every time point ngspice converges to it.
TRANSIENT_RELTOL = reltol(DEFAULT_RELTOL_OPTION)
# ngspice's absolute tolerance of a node's voltage, `vntol`, in volts: its
# default, as no PDK's `spiceinit` sets it and no analysis but an `Op` or a
# `Dc` under a gradient, which restores it after itself (tolerances.rs,
# `DEFAULT_VNTOL_OPTION`) and which no check that holds a value to a figure
# reads; decks_test.py checks both PDKs' descriptors and every deck without a
# gradient.
VNTOL = 1e-6
