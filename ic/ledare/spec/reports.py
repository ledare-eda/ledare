"""What a spec check's report holds beside its measurements and errors: the
summary of each expectation, and the names of the errors that are the
check's own rather than a spec method's.

The runner, which plans a check's simulations and writes its reports
(ic/ledare/spec/runner.py), imports this module and nothing of how reports
are read (ic/ledare/spec/reading.py), so that a change to how the spec test
or a table describes a report changes no input of the planning actions.
"""

from __future__ import annotations

import math

from ic.ledare.spec import measurement_pb2, spec_report_pb2

# The errors that a check records of itself, by the test that they name,
# rather than of one of the spec's methods: that the generator isn't
# deterministic, and that a gradient can't place the extracted netlist's
# fingers. The spec test judges them whichever methods it selects.
CHECKS = ("determinism", "places")


def summarize(report: spec_report_pb2.SpecReport) -> None:
    """Fills in `report.expectations` from its measurements."""
    groups: dict[tuple[str, str], list[measurement_pb2.Measurement]] = {}
    for measurement in report.measurements:
        groups.setdefault((measurement.test, measurement.label), []).append(measurement)
    del report.expectations[:]
    for (test, label), measurements in sorted(groups.items()):
        # NaN (e.g. a failed measurement) counts as the worst.
        worst = min(
            measurements,
            key=lambda m: (
                -math.inf if math.isnan(m.relative_margin) else m.relative_margin
            ),
        )
        failures = sum(1 for m in measurements if not m.passed)
        report.expectations.add(
            test=test,
            label=label,
            passed=failures == 0,
            evaluations=len(measurements),
            failures=failures,
            worst=worst,
        )
