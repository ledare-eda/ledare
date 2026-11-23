"""Tests the MOS capacitors' check of a block's circuit (mos_capacitors.py),
the sign-off report that the action writes with it (signoff/main.py), held
to
Ledare's estimate of its figure, and the sign-off test's verdict on its
finding, a decline of the estimate's among them, on circuits made up for
it."""

from __future__ import annotations

import contextlib
import io
import math
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare import exceptions_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.parts import Mosfet
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inp,
    no_connect,
    supply,
)
from ledare.signoff import answers_reading, main, report, report_pb2
from ledare.signoff.mos_capacitors import mos_capacitors

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")

# A figure of the test's own, in um^2.
FIGURE = 100.0
ANSWER = signoff_pb2.MosCapacitorArea(
    limits=signoff_pb2.MosCapacitorAreaLimit(
        at_most=Quantity(value=FIGURE, unit="um^2")
    ),
    source="a test's",
    guideline=True,
)

PORTS = (inp("a"), supply("vdd"), ground("vss"))


def _side(area_um2: float) -> int:
    """The side of a square gate of at least `area_um2`, in nm, on a 10 nm
    grid, so that a square area's side is exact."""
    return 10 * math.ceil(round(math.sqrt(area_um2) * 100, 6))


def _capacitor(
    area_um2: float, fingers: int = 1, multiplier: int = 1, pdk: pdk_lib.Pdk = GF180
) -> Mosfet:
    """A core NMOS of `pdk` of `fingers` square fingers, each `area_um2` of
    gate, `multiplier` times."""
    side = _side(area_um2)
    core = pdk.device_class("core")
    return core.nmos(w=side * fingers, l=side, fingers=fingers, multiplier=multiplier)


def _block(*devices: tuple[str, Mosfet, dict[str, str]], name: str = "caps") -> Block:
    """A block of `devices`, each its name, its part and its terminals'
    nets, its ports those of PORTS that they are on."""
    netlist = Netlist()
    for device, part, nets in devices:
        netlist.add(device, part, **nets)
    on = {net for _, _, nets in devices for net in nets.values()}
    return netlist.build(name, [port for port in PORTS if port.name in on])


# A decoupling capacitor, its drain, source and body on the ground.
DECOUPLING = {"d": "vss", "g": "vdd", "s": "vss", "b": "vss"}


def _total(block: Block, answer: signoff_pb2.MosCapacitorArea = ANSWER) -> float:
    """The gate area that the check finds in `block`, or 0 where it finds
    nothing."""
    found = mos_capacitors.findings(block.package, answer)
    return sum(f.value for f in found)


class FindingsTest(unittest.TestCase):
    def test_a_capacitor_over_the_figure_falls_short(self) -> None:
        """One finding, of the block, its gate area against the figure,
        which falls short: the test's verdict holds it."""
        block = _block(("M1", _capacitor(121), DECOUPLING))
        (finding,) = mos_capacitors.findings(block.package, ANSWER)
        self.assertEqual(
            (finding.hazard, finding.item, finding.unit),
            ("mos_capacitor_area", "MOS capacitors", "um^2"),
        )
        self.assertAlmostEqual(finding.value, 121, places=6)
        self.assertEqual(finding.limit, FIGURE)
        self.assertAlmostEqual(finding.ratio, 1.21, places=6)
        self.assertEqual((finding.source, finding.guideline), ("a test's", True))
        self.assertFalse(finding.HasField("x_um") or finding.HasField("y_um"))
        self.assertEqual(
            finding.context,
            "1 MOSFET wired as a capacitor, M1, 121 um^2",
        )
        self.assertTrue(answers_reading.falls_short(finding))

    def test_one_under_the_figure_doesn_t(self) -> None:
        """Under the figure, and at it, the finding is there, as the
        nearest, but doesn't fall short."""
        for area in (81, FIGURE):
            with self.subTest(area=area):
                block = _block(("M1", _capacitor(area), DECOUPLING))
                (finding,) = mos_capacitors.findings(block.package, ANSWER)
                self.assertFalse(answers_reading.falls_short(finding))

    def test_a_mosfet_not_so_wired_is_ignored(self) -> None:
        """A switch, its drain and source apart, and a device whose gate is
        on its drain and source's net too, which holds no voltage across its
        oxide, are no capacitors: the block has no finding."""
        big = _capacitor(400)
        block = _block(
            ("M1", big, {"d": "a", "g": "vdd", "s": "vss", "b": "vss"}),
            ("M2", big, {"d": "vss", "g": "vss", "s": "vss", "b": "vss"}),
        )
        self.assertEqual(mos_capacitors.findings(block.package, ANSWER), [])
        self.assertEqual(mos_capacitors.held(block.package), 0)

    def test_a_body_on_another_net_is_a_capacitor_still(self) -> None:
        """A capacitor between two nets other than its body's, its drain and
        source on one, its body on the rail, as the well bias's rules put
        it."""
        block = _block(
            ("M1", _capacitor(121), {"d": "a", "g": "vdd", "s": "a", "b": "vss"})
        )
        self.assertAlmostEqual(_total(block), 121, places=6)

    def test_devices_in_parallel_add_up(self) -> None:
        """Fingers, a multiplier and devices side by side each under the
        figure, together over it, as their oxide's defects cost yield
        together."""
        for name, block in (
            ("fingers", _block(("M1", _capacitor(36, fingers=3), DECOUPLING))),
            ("multiplier", _block(("M1", _capacitor(36, multiplier=3), DECOUPLING))),
            (
                "devices",
                _block(
                    ("M1", _capacitor(36), DECOUPLING),
                    ("M2", _capacitor(36), DECOUPLING),
                    ("M3", _capacitor(36), DECOUPLING),
                ),
            ),
        ):
            with self.subTest(name):
                (finding,) = mos_capacitors.findings(block.package, ANSWER)
                self.assertAlmostEqual(finding.value, 108, places=6)
                self.assertTrue(answers_reading.falls_short(finding))
        three = [(f"M{k}", _capacitor(36), DECOUPLING) for k in range(3)]
        self.assertEqual(mos_capacitors.held(_block(*three).package), 3)

    def test_a_placed_block_s_capacitors_count_where_it_is_placed(self) -> None:
        """A child's capacitors count in its parent, by the path of its
        instances, each placement once; a capacitor of the child whose
        drain and source the parent joins counts too."""
        child = _block(
            ("M1", _capacitor(36), DECOUPLING),
            ("M2", _capacitor(25), {"d": "a", "g": "vdd", "s": "vss", "b": "vss"}),
            name="child",
        )
        netlist = Netlist()
        netlist.add("X1", child, a=no_connect("n1"), vdd="vdd", vss="vss")
        # The parent joins the switch M2's drain to its source.
        netlist.add("X2", child, a="vss", vdd="vdd", vss="vss")
        parent = netlist.build("parent", [supply("vdd"), ground("vss")])
        self.assertEqual(
            [c.device for c in mos_capacitors.capacitors(parent.package)],
            ["X1:M1", "X2:M1", "X2:M2"],
        )
        self.assertAlmostEqual(_total(parent), 97, places=6)
        (finding,) = mos_capacitors.findings(parent.package, ANSWER)
        # Of the two as large, the first by name.
        self.assertEqual(
            finding.context, "3 MOSFETs wired as capacitors, the largest X1:M1, 36 um^2"
        )

    def test_a_cell_s_dummies_count_where_they_make_a_capacitor(self) -> None:
        """A dummy that a module's cell draws, its source and drain on a net
        of the module and its gate on its bulk, counts where it is placed, as
        a device of the netlist does; one whose source and drain are on its
        bulk too holds nothing across its oxide."""
        child = _block(("M1", _capacitor(36), DECOUPLING), name="child")
        netlist = Netlist()
        netlist.add("X1", child, vdd="vdd", vss="vss")
        netlist.add("M2", _capacitor(4), d=no_connect("n1"), g="vdd", s="vss", b="vss")
        parent = netlist.build("parent", [supply("vdd"), ground("vss")])
        side = _side(25)

        def drawn(drain: str) -> circuit_pb2.Device:
            """A dummy of 25 um^2, its source and drain on `drain`, its gate
            on its bulk, vss."""
            mosfet = circuit_pb2.Mosfet(d=drain, g="vss", s=drain, b="vss")
            mosfet.finger_width_nm = mosfet.length_nm = side
            return circuit_pb2.Device(name="dummy1", mosfet=mosfet)

        dummy, off = drawn("vdd"), drawn("vss")
        dummies = {child.name: [dummy], parent.name: [off]}
        self.assertEqual(
            [c.device for c in mos_capacitors.capacitors(parent.package, dummies)],
            ["X1:M1", "X1:dummy1"],
        )
        self.assertEqual(mos_capacitors.held(parent.package, dummies), 2)
        (finding,) = mos_capacitors.findings(parent.package, ANSWER, dummies)
        self.assertAlmostEqual(finding.value, 61, places=6)
        self.assertEqual(mos_capacitors.capacitors(parent.package)[1:], [])

    def test_an_area_prints_without_an_exponent(self) -> None:
        """Whole from 1000 um^2, to four figures below, so that a square
        millimetre reads 1000000."""
        self.assertEqual(
            [mos_capacitors.area(a) for a in (0.14, 36, 5501.2, 1e6, 1.5e7)],
            ["0.14", "36", "5501", "1000000", "15000000"],
        )
        block = _block(("M1", _capacitor(1e6), DECOUPLING))
        (finding,) = mos_capacitors.findings(block.package, ANSWER)
        self.assertEqual(
            finding.context, "1 MOSFET wired as a capacitor, M1, 1000000 um^2"
        )

    def test_an_answer_without_a_figure_finds_nothing(self) -> None:
        block = _block(("M1", _capacitor(400), DECOUPLING))
        unchecked = signoff_pb2.MosCapacitorArea(
            unchecked=pdk_pb2.Unchecked(reason="a test's")
        )
        self.assertEqual(_total(block, unchecked), 0)

    def test_spice_text_hides_its_devices(self) -> None:
        package = circuit_pb2.Package()
        package.CopyFrom(_block(("M1", _capacitor(4), DECOUPLING)).package)
        (top,) = [m for m in package.modules if m.name == package.top]
        top.external_spice.subckt = top.name
        with self.assertRaisesRegex(mos_capacitors.MosCapacitorError, "SPICE text"):
            mos_capacitors.findings(package, ANSWER)

    def test_a_placed_module_of_spice_text_names_its_path(self) -> None:
        child = _block(("M1", _capacitor(4), DECOUPLING), name="child")
        netlist = Netlist()
        netlist.add("X1", child, vdd="vdd", vss="vss")
        parent = netlist.build("parent", [supply("vdd"), ground("vss")])
        package = circuit_pb2.Package()
        package.CopyFrom(parent.package)
        (module,) = [m for m in package.modules if m.name == child.name]
        module.external_spice.subckt = module.name
        with self.assertRaisesRegex(
            mos_capacitors.MosCapacitorError,
            f"X1, a module of SPICE text \\({child.name}\\)",
        ):
            mos_capacitors.findings(package, ANSWER)


class DummiesTest(unittest.TestCase):
    def test_a_library_s_dummies_by_their_module(self) -> None:
        """The sign-off measure reads each cell's dummies by its name, its
        module's; a cell without any, or drawn elsewhere, has none."""
        dummy = circuit_pb2.Device(name="dummy1", mosfet=circuit_pb2.Mosfet(d="a"))
        library = cell_pb2.Library(
            cells=[
                cell_pb2.Cell(name="a", geometry=cell_pb2.Geometry(dummies=[dummy])),
                cell_pb2.Cell(name="b", geometry=cell_pb2.Geometry()),
                cell_pb2.Cell(name="c", external_gds=cell_pb2.ExternalGds()),
            ],
            top="a",
        )
        self.assertEqual(main.dummies(library), {"a": [dummy]})


def _report(block: Block, pdk: pdk_lib.Pdk) -> report_pb2.SignoffReport:
    """The report of the MOS capacitors' check of `block` on `pdk`, as the
    sign-off checks' action writes it (`main.check_mos_capacitors`,
    `main.record_estimated`), against the PDK's answer with what it leaves
    out filled from Ledare's estimates."""
    filled = main.checked_answers(pdk)
    found = report.report(block.name, pdk.name, filled.answers)
    held: dict[str, int] = {}
    main.check_mos_capacitors(
        found, block.package, filled.answers.mos_capacitor_area, held
    )
    main.record_estimated(found, filled, held)
    return found


class EstimateTest(unittest.TestCase):
    """The check on each PDK, against Ledare's estimate of its figure, as
    neither PDK gives one."""

    def test_each_pdk_s_filled_answer_has_a_figure(self) -> None:
        """The answer that the check reads, the PDK's with Ledare's estimates
        filled in, has a figure above 0, by which the check divides, and its
        source, on each PDK."""
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                answer = main.checked_answers(pdk).answers.mos_capacitor_area
                self.assertEqual(answer.WhichOneof("answer"), "limits")
                self.assertGreater(value_in(answer.limits.at_most, "um^2"), 0)
                self.assertTrue(answer.source)
                self.assertTrue(answer.guideline)

    def test_each_pdk_holds_the_estimate(self) -> None:
        """The capacitor is held against the estimate, which the report
        names with the one device that it held; a block without one has no
        finding, and the estimate held nothing."""
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                part = _capacitor(100, pdk=pdk)
                found = _report(_block(("M1", part, DECOUPLING)), pdk)
                self.assertIn("mos_capacitor_area", found.checked)
                self.assertNotIn(
                    "mos_capacitor_area", [u.hazard for u in found.unchecked]
                )
                (finding,) = found.findings
                self.assertEqual(finding.estimate, "estimated_mos_capacitor_area")
                self.assertTrue(finding.guideline)
                self.assertAlmostEqual(finding.value, 100, places=6)
                # Ledare's figure on both PDKs: a gate oxide's defect density
                # of 0.1 a cm^2 at a yield loss of 1e-5.
                self.assertEqual(finding.limit, 10_000)
                (estimated,) = found.estimated
                self.assertEqual(
                    (estimated.estimate, estimated.held),
                    ("estimated_mos_capacitor_area", 1),
                )
                switch = {"d": "a", "g": "vdd", "s": "vss", "b": "vss"}
                none = _report(_block(("M1", part, switch)), pdk)
                self.assertEqual(list(none.findings), [])
                self.assertEqual([e.held for e in none.estimated], [0])


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of a
    report whose
    MOS capacitors exceed Ledare's estimate: it fails, but where the target
    lists the item, or declines the estimate, which leaves the hazard
    unjudged."""

    def setUp(self) -> None:
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = directory / "signoff_report.binpb"
        self.outputs = directory / "outputs"
        self.outputs.mkdir()
        figure = main.checked_answers(GF180).answers.mos_capacitor_area
        # Two capacitors, together a tenth over the estimate's figure.
        part = _capacitor(value_in(figure.limits.at_most, "um^2") * 0.55)
        block = _block(("M1", part, DECOUPLING), ("M2", part, DECOUPLING))
        found = _report(block, GF180)
        self.report.write_bytes(found.SerializeToString())

    def _test(self, *arguments: str) -> tuple[int, str]:
        printed = io.StringIO()
        with (
            mock.patch.dict(
                os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
            ),
            contextlib.redirect_stdout(printed),
        ):
            code = answers_reading.main(
                ["signoff", f"--report={self.report}", *arguments]
            )
        return code, " ".join(printed.getvalue().split())

    def test_an_unlisted_shortfall_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("mos_capacitor_area: MOS capacitors:", printed)
        self.assertIn("which known_violations doesn't list on gf180mcuD", printed)

    def test_a_listed_one_passes(self) -> None:
        listed = self.report.parent / "mos_capacitor_area.binpb"
        listed.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="mos_capacitor_area",
                items=[
                    exceptions_pb2.ExtractedItem(
                        name="MOS capacitors", at_most=1.2, why="a test's"
                    )
                ],
            ).SerializeToString()
        )
        code, printed = self._test(f"--listed=mos_capacitor_area|{listed}")
        self.assertEqual(code, 0, printed)
        self.assertIn("known, at most 1.2: a test's", printed)

    def test_a_decline_leaves_it_unjudged(self) -> None:
        code, printed = self._test(
            "--declined-estimate=estimated_mos_capacitor_area|a test's decline"
        )
        self.assertEqual(code, 0, printed)
        self.assertIn("mos_capacitor_area: declined", printed)
        self.assertIn("declined: a test's decline", printed)


if __name__ == "__main__":
    unittest.main()
