"""Tests the speed-critical fanout's check of a block's circuit
(speed_critical_fanout.py), the sign-off report that the action writes
with it (signoff/program), held to gf180mcuD's figure and to Ledare's
estimate of
it on sky130A, and the sign-off test's verdict on its findings, a
block's decline of them and of the estimate among them, on circuits made
up for it."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare import exceptions_pb2
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.schematic.intents import SpeedCritical
from ledare.schematic.parts import Mosfet
from ledare.schematic.schematic import (
    Block,
    Netlist,
    clock,
    ground,
    no_connect,
    out,
)
from ledare.signoff import answers_reading, measuring, report_pb2
from ledare.signoff.speed_critical_fanout import speed_critical_fanout

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")

# GF180MCU's 14.1.4.1 c: "high fanout (>10)".
FIGURE = 10
ANSWER = signoff_pb2.SpeedCriticalFanout(
    limits=signoff_pb2.FanoutLimit(at_most=FIGURE),
    source="a test's",
    guideline=True,
)


def _nmos(pdk: pdk_lib.Pdk = GF180, fingers: int = 1, multiplier: int = 1) -> Mosfet:
    """A core NMOS of `pdk`, of `fingers` fingers, `multiplier` times."""
    core = pdk.device_class("core")
    return core.nmos(w=1000 * fingers, l=500, fingers=fingers, multiplier=multiplier)


def _gates(
    count: int,
    *,
    stated: bool = True,
    name: str = "gates",
    part: Mosfet | None = None,
) -> Block:
    """A block whose clock `clk` drives the gates of `count` NMOS, M1 to
    M`count`, each between its own output and the ground, stated
    speed-critical where `stated`, each of `part`, the least core NMOS by
    default; a module named `name`."""
    netlist = Netlist()
    for k in range(1, count + 1):
        netlist.add(f"M{k}", part or _nmos(), d=f"o{k}", g="clk", s="vss", b="vss")
    netlist.net("clk")
    if stated:
        netlist.add_intents(SpeedCritical("clk"))
    ports = [clock("clk"), *(out(f"o{k}") for k in range(1, count + 1)), ground("vss")]
    return netlist.build(name, ports)


def _fanout(
    block: Block, answer: signoff_pb2.SpeedCriticalFanout = ANSWER
) -> dict[str, float]:
    """Each finding's item of `block`, with its fanout."""
    return {
        f.item: f.value for f in speed_critical_fanout.findings(block.package, answer)
    }


class FindingsTest(unittest.TestCase):
    def test_a_fanout_of_the_figure_passes_and_one_more_fails(self) -> None:
        """A stated net that drives 10 devices' gates meets GF180MCU's
        figure, and one that drives 11 falls short of it: each a finding
        against the figure, which the test's verdict holds."""
        for count, short in ((FIGURE, False), (FIGURE + 1, True)):
            with self.subTest(count=count):
                (finding,) = speed_critical_fanout.findings(
                    _gates(count).package, ANSWER
                )
                self.assertEqual(
                    (finding.hazard, finding.item, finding.unit),
                    ("speed_critical_fanout", "clk", "devices"),
                )
                self.assertEqual(finding.value, count)
                self.assertEqual(finding.limit, FIGURE)
                self.assertAlmostEqual(finding.ratio, count / FIGURE)
                self.assertEqual(
                    (finding.source, finding.guideline), ("a test's", True)
                )
                self.assertEqual(answers_reading.falls_short(finding), short)
        (finding,) = speed_critical_fanout.findings(_gates(11).package, ANSWER)
        self.assertEqual(finding.context, "M1, M2, M3 and 8 more")
        (four,) = speed_critical_fanout.findings(_gates(4).package, ANSWER)
        self.assertEqual(four.context, "M1, M2, M3 and M4")

    def test_a_device_of_several_fingers_or_copies_counts_once(self) -> None:
        """A device's fingers and its multiplier are one input, as a logic
        gate's: 11 devices of 3 fingers, or of a multiplier of 3, are 11,
        and 4 such are 4, under the figure though their fingers are 12."""
        for part in (_nmos(fingers=3), _nmos(multiplier=3)):
            with self.subTest(fingers=part.fingers, multiplier=part.multiplier):
                self.assertEqual(_fanout(_gates(11, part=part)), {"clk": 11})
                (four,) = speed_critical_fanout.findings(
                    _gates(4, part=part).package, ANSWER
                )
                self.assertEqual(four.value, 4)
                self.assertFalse(answers_reading.falls_short(four))

    def test_only_a_gate_on_the_net_is_its_fanout(self) -> None:
        """A device whose drain or source alone is on the net, a resistor
        and a capacitor on it drive nothing that the net's edges switch; a
        MOSFET whose gate and drain are both on it counts once; and the
        count stops at the net: the gates that the resistor, R1, or a
        conducting channel, M4's, carry it on to, M2's and M5's, are
        another net's."""
        netlist = Netlist()
        netlist.add("M1", _nmos(), d="o1", g="clk", s="vss", b="vss")
        netlist.add("M2", _nmos(), d="clk", g="o1", s="vss", b="vss")
        resistor = GF180.resistor_class("poly_high").resistor(l=10_000)
        netlist.add("R1", resistor, a="clk", b="o1", body="vss")
        capacitor = GF180.capacitor_class("mim").capacitor(w=10_000, l=10_000)
        netlist.add("C1", capacitor, a="clk", b="vss")
        netlist.add("M3", _nmos(), d="clk", g="clk", s="vss", b="vss")
        netlist.add("M4", _nmos(), d="clk", g="o1", s="o2", b="vss")
        netlist.add("M5", _nmos(), d="o1", g="o2", s="vss", b="vss")
        netlist.add_intents(SpeedCritical("clk"))
        block = netlist.build(
            "loads", [clock("clk"), out("o1"), out("o2"), ground("vss")]
        )
        (net,) = speed_critical_fanout.nets(block.package)
        self.assertEqual((net.item, net.devices), ("clk", ("M1", "M3")))

    def test_a_placed_block_s_gates_count_through_its_port(self) -> None:
        """The devices of a block that the stated net drives through its
        port count, at every level, each by its path, each placement once:
        two children of 5 and one of the parent's own, 11, over the
        figure."""
        child = _gates(5, stated=False, name="child")
        netlist = Netlist()
        for x in ("X1", "X2"):
            netlist.add(
                x,
                child,
                clk="clk",
                vss="vss",
                **{f"o{k}": no_connect(f"{x.lower()}o{k}") for k in range(1, 6)},
            )
        netlist.add("M1", _nmos(), d="vss", g="clk", s="vss", b="vss")
        netlist.add_intents(SpeedCritical("clk"))
        middle = netlist.build("middle", [clock("clk"), ground("vss")])
        (net,) = speed_critical_fanout.nets(middle.package)
        self.assertEqual(net.devices[:3], ("M1", "X1:M1", "X1:M2"))
        self.assertEqual(len(net.devices), 11)
        # One level up, through a block that states nothing itself, the
        # parent's net drives them too.
        top = Netlist()
        top.add("X3", middle, clk="ck", vss="vss")
        top.add_intents(SpeedCritical("ck"))
        parent = top.build("parent", [clock("ck"), ground("vss")])
        self.assertEqual(_fanout(parent), {"ck": 11, "X3/clk": 11})
        self.assertEqual(speed_critical_fanout.held(parent.package), 2)
        nets = {net.item: net for net in speed_critical_fanout.nets(parent.package)}
        net = nets["ck"]
        self.assertIn("X3:M1", net.devices)
        self.assertIn("X3/X2:M5", net.devices)

    def test_a_placed_block_s_statement_stays_its_own(self) -> None:
        """A child's stated net is held within the child, where it is
        placed, by its path, whatever else the parent's net drives: its own
        block's check holds the same."""
        child = _gates(4, name="child")
        netlist = Netlist()
        outputs = {f"o{k}": no_connect(f"o{k}") for k in range(1, 5)}
        netlist.add("X1", child, clk="clk", vss="vss", **outputs)
        netlist.add("M1", _nmos(), d="vss", g="clk", s="vss", b="vss")
        parent = netlist.build("parent", [clock("clk"), ground("vss")])
        self.assertEqual(_fanout(parent), {"X1/clk": 4})

    def test_a_block_that_states_no_net_has_no_finding(self) -> None:
        """A circuit whose modules state no net speed-critical, however
        many gates its clock drives, has no stated net to check: no
        finding, and the check holds nothing."""
        block = _gates(12, stated=False)
        self.assertEqual(speed_critical_fanout.findings(block.package, ANSWER), [])
        self.assertEqual(speed_critical_fanout.held(block.package), 0)

    def test_an_answer_without_a_figure_finds_nothing(self) -> None:
        unchecked = signoff_pb2.SpeedCriticalFanout(
            unchecked=pdk_pb2.Unchecked(reason="a test's")
        )
        self.assertEqual(_fanout(_gates(12), unchecked), {})

    def test_spice_text_hides_its_devices(self) -> None:
        child = _gates(2, stated=False, name="child")
        netlist = Netlist()
        netlist.add(
            "X1",
            child,
            clk="clk",
            vss="vss",
            o1=no_connect("a"),
            o2=no_connect("b"),
        )
        netlist.add_intents(SpeedCritical("clk"))
        parent = netlist.build("parent", [clock("clk"), ground("vss")])
        package = circuit_pb2.Package()
        package.CopyFrom(parent.package)
        (module,) = [m for m in package.modules if m.name == child.name]
        module.external_spice.subckt = module.name
        with self.assertRaisesRegex(
            speed_critical_fanout.FanoutError,
            f"X1, a module of SPICE text \\({child.name}\\)",
        ):
            speed_critical_fanout.findings(package, ANSWER)


def _report(block: Block, pdk: pdk_lib.Pdk) -> report_pb2.SignoffReport:
    """The report of the speed-critical fanout's check of `block` on `pdk`, its part of the
    report that the sign-off checks' program writes of the circuit alone
    (`measuring.measure_circuit`), against the PDK's answer with what it
    leaves out filled from Ledare's estimates: the hazards unchecked, and
    its own findings, errors, run and estimates."""
    whole = measuring.measure_circuit(block.package, pdk)
    hazard = "speed_critical_fanout"
    return report_pb2.SignoffReport(
        cell=whole.cell,
        pdk=whole.pdk,
        unchecked=whole.unchecked,
        findings=[f for f in whole.findings if f.hazard == hazard],
        errors=[e for e in whole.errors if e.hazard == hazard],
        checked=[h for h in whole.checked if h == hazard],
        estimated=[e for e in whole.estimated if e.hazard == hazard],
    )


class AnswersTest(unittest.TestCase):
    """The check on each PDK: gf180mcuD's figure, GF180MCU's 14.1.4.1 c's,
    from its sign-off file, and sky130A's Ledare's estimate of it."""

    def test_gf180mcuD_holds_its_own_figure(self) -> None:
        found = _report(_gates(11), GF180)
        self.assertIn("speed_critical_fanout", found.checked)
        (finding,) = found.findings
        self.assertEqual(finding.limit, 10)
        self.assertEqual(finding.source, "GF180MCU design manual, 14.1.4.1 c")
        self.assertTrue(finding.guideline)
        self.assertEqual(finding.estimate, "")
        self.assertEqual(list(found.estimated), [])

    def test_sky130A_holds_ledare_s_estimate(self) -> None:
        """SkyWater gives no figure: Ledare's estimate, GF180MCU's, holds
        the net, which the report names with the net that it held; a block
        that states none has no finding, and the estimate held nothing."""
        found = _report(_gates(11, part=_nmos(SKY130)), SKY130)
        self.assertIn("speed_critical_fanout", found.checked)
        self.assertNotIn("speed_critical_fanout", [u.hazard for u in found.unchecked])
        (finding,) = found.findings
        self.assertEqual(finding.estimate, "estimated_speed_critical_fanout")
        self.assertEqual(finding.limit, 10)
        (estimated,) = found.estimated
        self.assertEqual(
            (estimated.estimate, estimated.held), ("estimated_speed_critical_fanout", 1)
        )
        none = _report(_gates(11, stated=False, part=_nmos(SKY130)), SKY130)
        self.assertEqual(list(none.findings), [])
        self.assertEqual([e.held for e in none.estimated], [0])


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of a
    report whose
    stated net drives 11 devices: it fails, but where the target declines
    the finding (`guideline_declines`, which reaches the test as `--known`
    beside `known_violations`), within its pinned ratio, or, on sky130A,
    declines Ledare's estimate, which leaves the hazard unjudged."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

    def _test(self, pdk: pdk_lib.Pdk, *arguments: str) -> tuple[int, str]:
        found = _report(_gates(11, part=_nmos(pdk)), pdk)
        path = self.directory / f"{pdk.name}_signoff_report.binpb"
        path.write_bytes(found.SerializeToString())
        printed = io.StringIO()
        with (
            mock.patch.dict(
                os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
            ),
            contextlib.redirect_stdout(printed),
        ):
            code = answers_reading.main(["signoff", f"--report={path}", *arguments])
        return code, " ".join(printed.getvalue().split())

    def test_an_undeclined_shortfall_fails(self) -> None:
        code, printed = self._test(GF180)
        self.assertEqual(code, 1, printed)
        self.assertIn("speed_critical_fanout: clk: 11.000 devices, 1.10 of 10", printed)

    def test_a_decline_is_honoured_within_its_ratio(self) -> None:
        accept = self.directory / "accept.binpb"
        accept.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="speed_critical_fanout",
                items=[
                    exceptions_pb2.ExtractedItem(
                        name="clk", at_most=1.1, why="a test's decline"
                    )
                ],
            ).SerializeToString()
        )
        code, printed = self._test(GF180, f"--listed=speed_critical_fanout|{accept}")
        self.assertEqual(code, 0, printed)
        self.assertIn("known, at most 1.1: a test's decline", printed)
        tight = self.directory / "tight.binpb"
        tight.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="speed_critical_fanout",
                items=[
                    exceptions_pb2.ExtractedItem(
                        name="clk", at_most=1.05, why="a test's decline"
                    )
                ],
            ).SerializeToString()
        )
        code, printed = self._test(GF180, f"--listed=speed_critical_fanout|{tight}")
        self.assertEqual(code, 1, printed)
        self.assertIn("beyond the 1.05", printed)

    def test_a_declined_estimate_leaves_it_unjudged(self) -> None:
        code, printed = self._test(
            SKY130,
            "--declined-estimate=estimated_speed_critical_fanout|a test's decline",
        )
        self.assertEqual(code, 0, printed)
        self.assertIn("speed_critical_fanout: declined", printed)


if __name__ == "__main__":
    unittest.main()
