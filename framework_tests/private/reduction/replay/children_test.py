# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Preflight checks for a mixed parent and two extracted children."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from google.protobuf import text_format

from framework_tests.private.reduction.replay.children import check, preflight
from ledare.sim.index_pb2 import Compiled
from ledare.sim.simulations_pb2 import StageSimulations
from ledare.spec.dut.dut_pb2 import BlockUnderTest
from ledare.spec.spec_report_pb2 import ChildForm, SpecReport


def _side(changed: bool) -> tuple[BlockUnderTest, StageSimulations, Compiled]:
    name = "parent_b" if changed else "parent_a"
    dut = BlockUnderTest()
    dut.report.module = dut.dut.testbench.top = name
    dut.report.netlist = SpecReport.SCHEMATIC
    top = dut.dut.testbench.modules.add(name=name)
    for field in ("driver", "load"):
        # Parent hashes straddle the driver in the canonical module order.
        child = "parent_aa" if field == "driver" else "load_extracted"
        top.netlist.instances.add(name="X" + field, module=child)
        entry = dut.report.child_forms.add(
            field=field,
            form=ChildForm.EXTRACTED,
            module=child,
            lvs_cell=field,
            lvs_gds_sha256="b" * 64,
        )
        m = dut.dut.testbench.modules.add(name=child)
        m.ports.add(name="gate")
        m.ports.add(name="gnd")
        cards = m.cards.cards
        cards.add(name="X1").device.nets.extend(["a", "gnd"])
        if changed and field == "load":
            note = "RC sizing experiment 4 nodes/4 cards to 3 nodes/3 cards."
            entry.resting.append(note)
            dut.report.resting.append(f"{field}: {note}")
            path = ["gate", "a"]
        else:
            path = ["gate", "via", "a"]
        for i, (a, b) in enumerate(zip(path, path[1:])):
            wire = cards.add(name=f"R{i}").resistor
            wire.nets.extend([a, b])
            wire.value = "2" if len(path) == 2 else "1"
        cap = cards.add(name="C1").capacitor
        cap.nets.extend([path[1], "gnd"])
        cap.value = "2f"
        pin = dut.dut.annotated.add(module=child).pins.add()
        pin.points.add().nodes.add(node="a")
    plan = StageSimulations()
    fixture = plan.fixtures.add()
    fixture.CopyFrom(dut.dut)
    bench = "testbench_" + ("b" if changed else "a") * 12
    fixture.testbench.top = bench
    fixture.testbench.modules.add(name=bench).netlist.instances.add(
        name="DUT", module=name
    )
    plan.simulations.add(invocation="awake").simulation.probes.append("DUT/sleep")
    index = Compiled()
    index.members.add(key=name, session=name, seeds=[0])
    index.simulations.add(member=0, seed=0).outputs.analyses.append("0.arrow")
    return dut, plan, index


class Children(unittest.TestCase):
    def _files(
        self, other: tuple[BlockUnderTest, StageSimulations, Compiled]
    ) -> list[Path]:
        root = Path(self.enterContext(TemporaryDirectory()))
        files = []
        for side in (_side(False), other):
            dut, plan, _ = side
            for fixture in (dut.dut, plan.fixtures[0]):
                fixture.testbench.modules.sort(key=lambda m: m.name)
            for item in side:
                path = root / f"{len(files)}.binpb"
                path.write_bytes(item.SerializeToString())
                files.append(path)
        return files

    def _check(
        self, other: tuple[BlockUnderTest, StageSimulations, Compiled]
    ) -> tuple[str, str]:
        return preflight(self._files(other), {"load"})

    def test_partial_and_complete_fallback(self) -> None:
        for changed in [True, False]:
            dut, plan, index = _side(changed)
            entry = dut.report.child_forms[0]
            note = "RC sizing experiment 4 nodes/4 cards to 4 nodes/4 cards. Kept the full extraction."
            entry.resting.append(note)
            dut.report.resting.append(f"{entry.field}: {note}")
            files = self._files((dut, plan, index))
            if changed:
                self.assertEqual(
                    preflight(files, {"driver", "load"}), ("parent_a", "parent_b")
                )
            else:
                with self.assertRaisesRegex(AssertionError, "no selected child"):
                    preflight(files, {"driver"})

    def test_two_forms_of_the_same_module(self) -> None:
        dut, plan, index = _side(True)
        dut.report.child_forms[0].module = dut.report.child_forms[1].module
        with self.assertRaisesRegex(
            AssertionError, "one child module requested in two forms"
        ):
            self._check((dut, plan, index))

    def test_complete_report(self) -> None:
        other = _side(True)
        files = self._files(other)
        for j in (3, 0):
            report = BlockUnderTest.FromString(files[j].read_bytes()).report
            report.measurements.add(
                test="awake", value=1, passed=True
            ).limit.at_most = 2
            report.expectations.add()
            path = files[j].with_suffix(".txtpb")
            path.write_text(text_format.MessageToString(report))
            files.insert(j, path)
        check(files, ["awake"], {"load"})
        trial = text_format.Parse(files[4].read_text(), SpecReport())
        trial.measurements[0].value = 1.5
        files[4].write_text(text_format.MessageToString(trial))
        with self.assertRaises(AssertionError):
            check(files, ["awake"], {"load"})
        trial.measurements[0].value = 1
        trial.module = "parent_a"
        files[4].write_text(text_format.MessageToString(trial))
        with self.assertRaises(AssertionError):
            check(files, ["awake"], {"load"})

    def test_child_selection(self) -> None:
        self.assertEqual(self._check(_side(True)), ("parent_a", "parent_b"))
        dut, plan, index = _side(True)
        dut.report.child_forms[1].lvs_gds_sha256 = ""
        with self.assertRaises(AssertionError):
            self._check((dut, plan, index))
        dut, plan, index = _side(True)
        plan.simulations[0].simulation.probes.append("DUT/Xload/a")
        with self.assertRaises(AssertionError):
            self._check((dut, plan, index))

    def test_exact_placement_and_unchanged_sibling(self) -> None:
        for i in [1, 2]:
            dut, plan, index = _side(True)
            for fixture in [dut.dut, plan.fixtures[0]]:
                fixture.testbench.modules[i].cards.cards[-1].capacitor.value = "1f"
            with self.assertRaises(AssertionError):
                self._check((dut, plan, index))
        dut, plan, index = _side(True)
        plan.fixtures[0].testbench.modules[2].cards.cards[-1].capacitor.value = "1f"
        with self.assertRaises(AssertionError):
            self._check((dut, plan, index))

    def test_protected_tap(self) -> None:
        dut, plan, index = _side(True)
        for fixture in [dut.dut, plan.fixtures[0]]:
            cards = fixture.testbench.modules[2].cards.cards
            cards[0].device.nets[0] = "other"
            cards[1].resistor.nets[1] = "other"
            cards[2].capacitor.nets[0] = "other"
        with self.assertRaisesRegex(AssertionError, "lost pin tap"):
            self._check((dut, plan, index))
        dut, plan, index = _side(True)
        for fixture in [dut.dut, plan.fixtures[0]]:
            fixture.testbench.modules[2].cards.cards[1].resistor.nets[0] = "gnd"
        with self.assertRaisesRegex(AssertionError, "moved pin tap to another wire"):
            self._check((dut, plan, index))


if __name__ == "__main__":
    unittest.main()
