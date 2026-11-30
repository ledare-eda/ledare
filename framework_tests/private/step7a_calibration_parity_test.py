# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7a's temporary parity scaffold (proposals/measurement_api.md, step 7,
7a), which 7h removes: on every real block whose symmetry calibration asks
for anything, the symmetry crate's `plan_calibrations`, which the Rust
planner is to call, held to the requests that the build's Python planner
collected through the check's program, a run a request (calibration.py's
`plan`, symmetry_program.py's `planned`), in their order and to the byte;
and each passive unit's resting words, which the planner gives through the
crate `estimates` (estimates.py's `resting`), held to the old Python's
(step7a_oracle.py).

    step7a_calibration_parity_test --pool=<label> <files>... ...

Each pool's files are `_symmetry_parity_inputs`' (ledare/ledare.bzl): its
terminal manifest, whose calibration's plan the planner wrote, the layout's
circuit and the extracted netlist. The readings are those that `planned`
builds of them, at the plan's operating point. The pools given are BUILD's
list, which the base's `pool_gate` listing found, apart from what this
compares; each must ask for something, so that none passes for want of a
request."""

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import estimates, mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.measure import _step7a_parity, step7a_oracle
from ledare.signoff.symmetry import calibration_pb2, mirror, symmetry_program
from ledare.spec import preparation_pb2

PDKS = ("gf180mcuD", "sky130A")

POOLS: dict[str, list[str]] = {}


def _plan(manifest: Path) -> calibration_pb2.CalibrationPlan:
    """The calibration's plan that the planner wrote in the pool's terminal
    manifest."""
    plan = preparation_pb2.Preparation.FromString(manifest.read_bytes())
    (state,) = (
        invocation.state
        for invocation in plan.invocations
        if invocation.state.type_name == "ledare.CalibrationState"
    )
    return calibration_pb2.CalibrationState.FromString(state.payload).plan


def _pdk_of(label: str) -> pdk_lib.Pdk:
    (name,) = (name for name in PDKS if label.endswith("_" + name))
    return pdk_lib.load(name)


class CalibrationParityTest(unittest.TestCase):
    def test_the_rust_requests_are_the_python_planners(self) -> None:
        self.assertTrue(POOLS)
        found = runfiles.Create()
        assert found is not None
        requests = passives = 0
        for label, files in sorted(POOLS.items()):
            paths = [Path(found.Rlocation(path) or path) for path in files]
            (manifest,) = (p for p in paths if p.name.startswith("stage_"))
            (circuit,) = (p for p in paths if p.name.endswith("_circuit.binpb"))
            (spice,) = (p for p in paths if p.suffix == ".spice")
            plan = _plan(manifest)
            pdk = _pdk_of(label)
            package = circuit_pb2.Package.FromString(circuit.read_bytes())
            operating = (
                mirror.OperatingPoint(
                    {d: dict(t.amperes) for d, t in plan.currents.items()},
                    lambda unit, amperes: 1.0,
                    {d: dict(t.volts) for d, t in plan.voltages.items()},
                )
                if plan.has_operating_point
                else None
            )
            readings = symmetry_program._readings(
                pdk, spice.read_text(), package, operating, None, refuse=False
            )
            cells = {
                c.extracted_cell: c.cell
                for c in pdk.descriptor.capacitor_classes
                if c.extracted_cell
            }
            rust = [
                (kind, bytes(request), amperes)
                for kind, request, amperes in _step7a_parity.plan_calibrations(
                    package.SerializeToString(), readings, cells
                )
            ]
            python = [
                ("unit", c.passive.SerializeToString(deterministic=True), 0.0)
                if c.HasField("passive")
                else ("sigma", c.unit.SerializeToString(deterministic=True), c.amperes)
                for c in plan.calibrations
            ]
            with self.subTest(pool=label):
                self.assertTrue(python, "a pool whose calibration asks for nothing")
                self.assertEqual(rust, python)
            requests += len(python)
            estimated = mismatch_estimates.load(pdk)
            for c in plan.calibrations:
                if not c.HasField("passive"):
                    continue
                cell = getattr(c.passive, c.passive.WhichOneof("kind") or "").cell
                with self.subTest(pool=label, cell=cell):
                    self.assertEqual(c.resting, estimates.resting(pdk, cell, estimated))
                    self.assertEqual(
                        c.resting, step7a_oracle.resting(pdk, cell, estimated)
                    )
                passives += 1
        print(f"{len(POOLS)} pools, {requests} requests, {passives} passive units")


def _arguments(argv: list[str]) -> list[str]:
    """Each `--pool=<label>` and the files after it, into `POOLS`; the
    rest, unittest's."""
    rest: list[str] = []
    label = None
    for argument in argv:
        if argument.startswith("--pool="):
            label = argument.removeprefix("--pool=")
            POOLS[label] = []
        elif label is not None and not argument.startswith("-"):
            POOLS[label].append(argument)
        else:
            rest.append(argument)
    return rest


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0], *_arguments(sys.argv[1:])])
