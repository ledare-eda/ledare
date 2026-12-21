# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The paired spec checks must reject changes hidden by a final verdict."""

import subprocess
import tempfile
import unittest
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

from framework_tests.private.reduction.replay.compare import (
    _charge,
    _comparable,
    _components,
    _members,
    inputs,
    preflight,
)
from ledare.circuit.circuit_pb2 import Module
from ledare.sim.index_pb2 import Compiled
from ledare.sim.simulations_pb2 import StageSimulations
from ledare.spec.measurement_pb2 import Measurement


class Comparison(unittest.TestCase):
    def test_connections_and_coupling(self) -> None:
        dut = Module()
        dut.ports.add(name="left")
        dut.ports.add(name="right")
        cards = dut.cards.cards
        cards.add(name="X").device.nets.extend(["a", "b"])
        wire = cards.add(name="R").resistor
        wire.nets.extend(["left", "a"])
        for i, tap in enumerate(["left", "a"]):
            cap = cards.add(name=f"C{i}").capacitor
            cap.nets.extend([tap, "right"])
            cap.value = "1f"
        labels = _components(dut)
        self.assertEqual(labels, {"left": "0", "a": "0", "right": "1", "b": "3"})
        self.assertEqual(_charge(dut, labels), {("0", "1"): 2e-15})
        wire.nets[0] = "right"
        self.assertEqual(_components(dut)["a"], "1")
        self.assertNotEqual(_charge(dut, _components(dut)), _charge(dut, labels))
        cards.add(name="R2").resistor.nets.extend(["left", "a"])
        with self.assertRaises(AssertionError):
            _components(dut)

    def test_internal_observations(self) -> None:
        plan = StageSimulations()
        sim = plan.simulations.add().simulation
        index = Compiled()
        index.members.add(key="a", session="s", seeds=[0])
        index.simulations.add()
        with tempfile.TemporaryDirectory() as directory:
            stage = Path(directory) / "stage"
            compiled = Path(directory) / "compiled"
            compiled.write_bytes(index.SerializeToString())
            sim.probes.append("DUT/X1/mid")
            stage.write_bytes(plan.SerializeToString())
            with self.assertRaises(AssertionError):
                inputs(stage, compiled)
            inputs(stage, compiled, verified=True)
            del sim.probes[:]
            sim.broken.append("DUT/M1.g")
            stage.write_bytes(plan.SerializeToString())
            with self.assertRaises(AssertionError):
                inputs(stage, compiled)
            inputs(stage, compiled, verified=True)
            for field in ("readings", "saves", "meters", "kept"):
                with self.subTest(field=field):
                    if field == "kept":
                        sim.kept.add()
                    else:
                        getattr(sim, field).append("extra")
                    stage.write_bytes(plan.SerializeToString())
                    with self.assertRaises(AssertionError):
                        inputs(stage, compiled, verified=True)
                    sim.ClearField(field)

            # A failing verifier stops preflight before it trusts either plan.
            verifier = Path(directory) / "check"
            other = Path(directory) / "other"
            with patch(
                "subprocess.run", side_effect=subprocess.CalledProcessError(1, "check")
            ) as run:
                with self.assertRaises(subprocess.CalledProcessError):
                    preflight([stage, compiled, other, compiled], verifier)
                run.assert_called_once_with(
                    [verifier, "--verify-observations", stage, other], check=True
                )

    def test_session_slots(self) -> None:
        index = Compiled()
        for i in range(2):
            m = index.members.add(key=str(i), session="abc", seeds=[1])
            m.records.add(record=f"m{i}_read_back_0", seed=1)
            m.records.add(record="read_back_1", seed=1, shared=True)
            index.simulations.add(member=i, seed=1).outputs.analyses.append(
                f"m{i}_0_0.arrow"
            )
        other = deepcopy(index)
        for i in range(2):
            m = other.members[i]
            m.key = str(23 - i)
            m.session = "def"
            m.records[0].record = f"m{1 - i}_read_back_0"
            other.simulations[i].outputs.analyses[0] = f"m{1 - i}_0_0.arrow"
        wrong = deepcopy(other)
        wrong.simulations[1].outputs.analyses[0] = wrong.simulations[
            0
        ].outputs.analyses[0]
        with self.assertRaises(AssertionError):
            _comparable(wrong)
        wrong = deepcopy(other)
        wrong.simulations[0].seed = 2
        with self.assertRaises(AssertionError):
            _comparable(wrong)
        _comparable(index)
        _comparable(other)
        self.assertEqual(index, other)
        wrong = deepcopy(other)
        wrong.members[1].records[1].record = "different"
        self.assertNotEqual(index, wrong)
        other.simulations[1].estimates.append("extra")
        self.assertNotEqual(index, other)

    def test_members_behind_the_reported_value(self) -> None:
        a = Measurement(value=2.0, passed=True)
        a.limit.at_most = 2.1
        a.every.key = "b"
        a.every.count = 2
        a.every.members.add(key="a", value=1.0, estimate=0.99)
        a.every.members.add(key="b", value=2.0, estimate=1.99)
        a.sampled.samples = 100
        a.sampled.estimate = 1.99
        a.group.reductions.add(value=1.0).members.add(value=0.5)
        b = deepcopy(a)
        b.limit.at_most = 2.101
        self.assertFalse(_members(deepcopy(a), b))
        b = deepcopy(a)
        b.limit.at_most = 2.2
        self.assertTrue(_members(deepcopy(a), b))
        b = deepcopy(a)
        b.every.members[0].estimate = 0.95
        self.assertTrue(_members(deepcopy(a), b))
        b = deepcopy(a)
        b.group.reductions[0].members[0].value = 0.52
        self.assertTrue(_members(deepcopy(a), b))
        b = deepcopy(a)
        b.sampled.samples = 99
        with self.assertRaises(AssertionError):
            _members(deepcopy(a), b)


if __name__ == "__main__":
    unittest.main()
