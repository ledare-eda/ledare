# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The poly checks' names, and their holding of runs of poly to a figure.

The poly checks hold each run of a layout's poly that carries a DC current,
at its use's supplies, against the figures of the PDK's answer to the
hazard that the check holds (`PolyCurrents` in ledare/pdk/signoff.proto),
filled from Ledare's estimates where it leaves one out:
`poly_currents`, the most current per um of a run's width, and
`narrow_poly`, a guideline, the least width of a run whose DC drop between
its ends is critical, at a drop figure or above, each a check of its own
with its own action and test. Poly is meshed in each net's network as the
electromigration check meshes metal, at poly's resistance per square, which
the sign-off file gives (its configuration's `poly_resistance`), joined to the net's
metal by its contacts, a gate's current entering it over its channel and a
resistor's each head of poly where its body meets it
(ledare/toolbox/signoff/poly_currents/poly.rs), so that a run of poly carries
what flows through it however it is drawn. The check reads the
electromigration check's pool at each DC state that the block's spec
declares, and no activity (poly_currents.rs's `ACTIVITIES_UNCHECKED`).

The checks are the crate `signoff_poly_currents`'s (poly_currents.rs,
proposals/done/layout_in_rust.md, step 16g), which their program runs of each
hazard (poly_currents_report.rs), the program of each action, which a sweep
and a test run as a process (poly_currents_program.py). The report
(`PolyCurrentsReport`, ledare/signoff/poly_currents/poly_currents_report.proto)
says what ran. The test's verdict is
ledare/signoff/poly_currents/poly_currents_reading.rs's, a library apart. This
module keeps the hazards' names and their figures' fields."""

from __future__ import annotations

# The hazards, their fields of `HazardAnswers`, which name the checks in
# `known_violations` and `unchecked` too, each with its figure's field of
# `PolyFigure`.
CURRENTS = "poly_currents"
NARROW = "narrow_poly"
FIGURES = {CURRENTS: "at_most", NARROW: "least_width_multiple"}

# The unit in which the check reads each figure of `PolyFigure` that is a
# quantity; a multiple is a number.
UNITS = {"at_most": "mA/um", "drop": "mV"}
