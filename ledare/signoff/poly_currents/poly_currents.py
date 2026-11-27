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
the sign-off file gives (`Signoff.poly_resistance`), joined to the net's
metal by its contacts, a gate's current entering it over its channel and a
resistor's each head of poly where its body meets it
(ledare/signoff/electromigration/poly.rs), so that a run of poly carries
what flows through it however it is drawn. The check reads the
electromigration check's pool at each DC state that the block's spec
declares, and no activity (poly_currents.rs's `ACTIVITIES_UNCHECKED`).

The checks are the crate `signoff_poly_currents`'s (poly_currents.rs,
proposals/layout_in_rust.md, step 16g), which their program runs of each
hazard (poly_currents_report.rs), the program of each action, which a sweep
and a test run as a process (poly_currents_program.py). The report
(`PolyCurrentsReport`, poly_currents_report.proto) says what ran. The
test's verdict is poly_currents_reading.py's, a library apart. This module
keeps the hazards' names and their figures' fields, and holds a fixture's
runs to a figure through the crate (`held`), as the conformance test does,
which measures runs of its own (poly.py's `measure_poly_entering`)."""

from __future__ import annotations

from collections.abc import Sequence

from ledare.signoff.electromigration.poly import Run
from ledare.signoff.poly_currents import _poly_currents, poly_currents_report_pb2

# The hazards, their fields of `Signoff`, which name the checks in
# `known_violations` and `unchecked` too, each with its figure's field of
# `PolyFigure`.
CURRENTS = "poly_currents"
NARROW = "narrow_poly"
FIGURES = {CURRENTS: "at_most", NARROW: "least_width_multiple"}

# The unit in which the check reads each figure of `PolyFigure` that is a
# quantity; a multiple is a number.
UNITS = {"at_most": "mA/um", "drop": "mV"}


def held(
    runs: Sequence[Run],
    hazard: str,
    figure: float,
    least_um: float = 0.0,
    drop_mv: float = 0.0,
) -> list[poly_currents_report_pb2.PolyNet]:
    """`runs`, by net, in their order, each net held to `figure`, the
    hazard's, as the check holds them (poly_currents.rs's `held`):
    `poly_currents`' current per um, within the operating point's reltol of
    itself; `narrow_poly`'s multiple of `least_um`, the poly layer's least
    width, over it where a run is narrower and its drop is critical, at
    `drop_mv` or above. Raises ZeroDivisionError for a run of no width."""
    # Each state crosses by its place among those named.
    ats = list(
        dict.fromkeys(
            at for run in runs for at in (run.at, run.drop_at) if at is not None
        )
    )
    place = {at: k for k, at in enumerate(ats)}
    return [
        poly_currents_report_pb2.PolyNet.FromString(net)
        for net in _poly_currents.held(
            [
                (
                    run.net,
                    (run.ma_per_um, run.width_um, run.narrowest_um, run.x_um, run.y_um),
                    place[run.at],
                    (run.resistances, run.exit),
                    list(run.shapes),
                    (run.instance, run.instance_net),
                    (
                        run.drop_mv,
                        None if run.drop_at is None else place[run.drop_at],
                        run.drop_resistances,
                        run.drop_exit,
                    ),
                    (run.judged_ma_per_um, run.judged_drop_mv),
                )
                for run in runs
            ],
            [(at.state, at.condition) for at in ats],
            hazard,
            figure,
            least_um,
            drop_mv,
        )
    ]
