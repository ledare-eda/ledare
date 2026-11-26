"""Tests the well bias's check of a block's circuit (well_bias.py), the
sign-off report that the action writes with it (signoff/program), and the
sign-off
test's verdict on its findings, on circuits made up for it. The second
rings' tests hold the Rust path that main.py reads them through
(`_report.Cells`, signoff/cells/rings.rs) to the Python's
(`_ring_findings_alike`)."""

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
from ledare.layout import subcells
from ledare.layout.cell import Cell, GuardRingStatement
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.schematic.schematic import (
    Block,
    Netlist,
    PortSpec,
    bias,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import _report, answers_reading, diagrams, measuring, report_pb2
from ledare.signoff.well_bias import well_bias

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")
RULES = signoff_lib.load(GF180).well_bias
CORE = GF180.device_class("core")
DIODES = well_bias.junctions(GF180.descriptor)

# The ports of an inverter, and of every block here but where a test says.
PORTS = (inp("a"), out("y"), supply("vdd"), ground("vss"))


def _inverter(
    name: str = "inverter",
    pmos: tuple[str, str] = ("vdd", "vdd"),
    nmos: tuple[str, str] = ("vss", "vss"),
    ports: tuple[PortSpec, ...] = PORTS,
) -> Block:
    """An inverter on GF180MCU from `a` to `y`: its PMOS's source and body
    on the nets `pmos`, its NMOS's on `nmos`; a PMOS's source on another net
    than vdd is fed from vdd by a tail, MT, its body on vdd."""
    netlist = Netlist()
    if pmos[0] != "vdd":
        tail = CORE.pmos(w=1000, l=CORE.min_length_nm)
        netlist.add("MT", tail, d=pmos[0], g="a", s="vdd", b="vdd")
    netlist.add(
        "MP",
        CORE.pmos(w=1000, l=CORE.min_length_nm),
        d="y",
        g="a",
        s=pmos[0],
        b=pmos[1],
    )
    netlist.add(
        "MN",
        CORE.nmos(w=1000, l=CORE.min_length_nm),
        d="y",
        g="a",
        s=nmos[0],
        b=nmos[1],
    )
    return netlist.build(name, ports)


def _found(block: Block, hazard: signoff_pb2.WellBias = RULES) -> dict[str, str]:
    """Each finding of `block`'s circuit, its item's context."""
    found = well_bias.findings(block.package, hazard, DIODES)
    return {f.item: f.context for f in found}


class FindingsTest(unittest.TestCase):
    def test_bodies_on_the_supply_and_ground_find_nothing(self) -> None:
        self.assertEqual(_found(_inverter()), {})

    def test_a_source_tied_pmos_falls_short_of_the_rule(self) -> None:
        """A PMOS in a well of its own, on its source, as the folded
        cascode's input pair is: a finding of a rule, by the device, with
        the descriptor's source, no figure and no place."""
        block = _inverter(pmos=("tail", "tail"))
        (finding,) = well_bias.findings(block.package, RULES, DIODES)
        self.assertEqual(
            (finding.hazard, finding.item, finding.value, finding.limit),
            ("well_bias", "MP", 0, 0),
        )
        self.assertEqual(finding.ratio, 0)
        self.assertEqual(finding.unit, "")
        self.assertFalse(finding.HasField("x_um") or finding.HasField("y_um"))
        self.assertEqual((finding.source, finding.guideline), (RULES.source, True))
        self.assertEqual(
            finding.context,
            "its body, an n-well, on tail, no port; LU.9 asks for a SUPPLY port's net",
        )

    def test_a_body_on_a_port_of_another_role(self) -> None:
        """An n-well on a bias port or the ground, the substrate on the
        supply: each falls short, saying the port's role."""
        ports = (*PORTS, bias("vb"))
        self.assertEqual(
            _found(_inverter(pmos=("vdd", "vb"), nmos=("vss", "vdd"), ports=ports)),
            {
                "MN": "its body, the substrate, on vdd, a SUPPLY port; LU.10 asks "
                "for a GROUND port's net",
                "MP": "its body, an n-well, on vb, a BIAS port; LU.9 asks for a "
                "SUPPLY port's net",
            },
        )
        self.assertEqual(
            list(_found(_inverter(pmos=("vdd", "vss")))), ["MP"], "on the ground"
        )

    def test_a_resistor_s_body_is_the_substrate(self) -> None:
        resistor = GF180.resistor_class("poly_high").resistor(l=10000)
        for body, found in (("vss", set()), ("vdd", {"R1"})):
            with self.subTest(body):
                netlist = Netlist()
                netlist.add("R1", resistor, a="vdd", b="y", body=body)
                netlist.add("R2", resistor, a="y", b="vss", body="vss")
                block = netlist.build(
                    "divider", (out("y"), supply("vdd"), ground("vss"))
                )
                self.assertEqual(set(_found(block)), found)

    def test_a_diode_s_body_by_its_junction(self) -> None:
        """A P+ diode's body is its n-well, its cathode, and an N+ diode's
        the substrate, its anode: a P+ diode reverse-biased from the ground
        to an internal 1 V bias net, its well below the supply, falls short
        of LU.9, as does an N+ diode whose anode is on the supply, of
        LU.10, in a child as in the block; on the supply and the ground
        they find nothing. A diode of a cell of no class is the check's
        error."""
        pdiode = GF180.diode_class("pdiode").diode(w=1000, l=1000)
        ndiode = GF180.diode_class("ndiode").diode(w=1000, l=1000)
        netlist = Netlist()
        netlist.add("D1", pdiode, a="vss", c="vbias")
        netlist.add("D2", ndiode, a="vdd", c="y")
        netlist.add("D3", pdiode, a="y", c="vdd")
        netlist.add("D4", ndiode, a="vss", c="y")
        netlist.add(
            "R1",
            GF180.resistor_class("poly_high").resistor(l=10000),
            a="vdd",
            b="vbias",
            body="vss",
        )
        child = netlist.build("diodes", (out("y"), supply("vdd"), ground("vss")))
        found = {
            "D1": "its body, an n-well, on vbias, no port; LU.9 asks for a SUPPLY "
            "port's net",
            "D2": "its body, the substrate, on vdd, a SUPPLY port; LU.10 asks "
            "for a GROUND port's net",
        }
        self.assertEqual(_found(child), found)
        netlist = Netlist()
        netlist.add("X1", child, y="y", vdd="vdd", vss="vss")
        parent = netlist.build("parent", (out("y"), supply("vdd"), ground("vss")))
        self.assertEqual(sorted(_found(parent)), ["X1:D1", "X1:D2"])
        with self.assertRaisesRegex(well_bias.WellBiasError, "of no diode class"):
            well_bias.findings(child.package, RULES, {})

    def test_a_placed_block_s_body_is_where_its_parent_joins_it(self) -> None:
        """A child's body on its own port is held where the parent joins
        that port, and one on a net of its own wherever it is placed, each
        by the path of its instances, through a block placed in a block
        too."""
        child = _inverter()
        tied = _inverter("tied", pmos=("tail", "tail"))
        netlist = Netlist()
        netlist.add("X1", child, a="a", y="y", vdd="vdd", vss="vss")
        # Its supply on a net of the parent's, no port.
        netlist.add("X2", child, a="a", y="y", vdd="mid", vss="vss")
        netlist.add("X3", tied, a="a", y="y", vdd="vdd", vss="vss")
        netlist.add(
            "M1",
            CORE.pmos(w=1000, l=CORE.min_length_nm),
            d="mid",
            g="a",
            s="vdd",
            b="vdd",
        )
        parent = netlist.build("parent", PORTS)
        self.assertEqual(
            _found(parent),
            {
                "X2:MP": "its body, an n-well, on mid, no port; LU.9 asks for a "
                "SUPPLY port's net",
                "X3:MP": "its body, an n-well, on tail of X3, no port of the block; "
                "LU.9 asks for a SUPPLY port's net",
            },
        )
        netlist = Netlist()
        netlist.add("XP", parent, a="a", y="y", vdd="vdd", vss="vss")
        grandparent = netlist.build("grandparent", PORTS)
        self.assertEqual(sorted(_found(grandparent)), ["XP/X2:MP", "XP/X3:MP"])

    def test_a_pdk_that_doesn_t_answer_by_its_rules_finds_nothing(self) -> None:
        block = _inverter(pmos=("tail", "tail"))
        self.assertEqual(_found(block, signoff_lib.load(SKY130).well_bias), {})
        unchecked = signoff_pb2.WellBias(unchecked=pdk_pb2.Unchecked(reason="a test's"))
        self.assertEqual(_found(block, unchecked), {})

    def test_spice_text_hides_its_bodies(self) -> None:
        package = circuit_pb2.Package()
        package.CopyFrom(_inverter().package)
        (top,) = [m for m in package.modules if m.name == package.top]
        top.external_spice.subckt = top.name
        with self.assertRaisesRegex(well_bias.WellBiasError, "SPICE text"):
            well_bias.findings(package, RULES, DIODES)


def _ringed(net: str, outer: str = "vdd") -> tuple[Block, Cell]:
    """An NMOS from `outer` to vss, gated by g, and its cell, which records
    a second ring of an n-well's taps on `net` around its ring, as a
    layout's cell records one (cell.proto's `GuardRing.around`)."""
    netlist = Netlist()
    netlist.add(
        "M1", CORE.nmos(w=1000, l=CORE.min_length_nm), d=outer, g="g", s="vss", b="vss"
    )
    block = netlist.build("ringed", [supply(outer), inp("g"), ground("vss")])
    cell = Cell(block.module.name)
    side = Rect(0, 0, 2000, 2000)
    cell.guard_rings = [
        GuardRingStatement(
            "second", net, True, ("M1",), side, side, side, side, 4, "guard"
        )
    ]
    cell.freeze()
    return block, cell


_python_ring_findings = well_bias.ring_findings


def _ring_findings_alike(
    cell: Cell, package: circuit_pb2.Package, hazard: signoff_pb2.WellBias
) -> list[report_pb2.SignoffFinding]:
    """`well_bias.ring_findings`, held to the Rust path's, of the cells read
    of their message (`_report.Cells`): the same findings, and as many
    second rings held as `second_rings` gives."""
    found = _python_ring_findings(cell, package, hazard)
    cells = _report.Cells(
        cell.library(GF180.name).SerializeToString(),
        package.SerializeToString(),
        GF180.descriptor.SerializeToString(),
        TechError,
    )
    rust = [
        report_pb2.SignoffFinding.FromString(f)
        for f in cells.well_bias_rings(hazard.SerializeToString())
    ]
    if rust != found:
        raise AssertionError(f"the Rust path found {rust} where the Python {found}")
    modules = {m.name: m for m in package.modules}
    if cells.second_rings() != len(list(well_bias.second_rings(cell, modules))):
        raise AssertionError("the Rust path holds other second rings")
    return found


class SecondRingTest(unittest.TestCase):
    """A second ring's net, as the cells record its ring, held to a port's
    role as a body's is: an n-well's ring on a SUPPLY port's net."""

    def setUp(self) -> None:
        patched = mock.patch.object(well_bias, "ring_findings", _ring_findings_alike)
        patched.start()
        self.addCleanup(patched.stop)

    def test_a_second_ring_on_a_supply_port_passes(self) -> None:
        block, cell = _ringed("vdd")
        self.assertEqual(well_bias.ring_findings(cell, block.package, RULES), [])
        modules = {m.name: m for m in block.package.modules}
        self.assertEqual(len(list(well_bias.second_rings(cell, modules))), 1)

    def test_a_second_ring_on_another_net_falls_short(self) -> None:
        for net, where in (
            ("g", "on g, a SIGNAL port"),
            ("vss", "on vss, a GROUND port"),
            ("mid", "on mid, no port"),
        ):
            with self.subTest(net):
                block, cell = _ringed(net)
                (found,) = well_bias.ring_findings(cell, block.package, RULES)
                self.assertEqual(found.item, "second")
                self.assertIn(where, found.context)
                self.assertIn("asks for a SUPPLY port's net", found.context)
                self.assertIn("around ring 'guard'", found.context)

    def test_a_flattened_subcells_second_ring_is_held_by_its_path(self) -> None:
        """A second ring of a subcell that the cell's drawing flattened, on
        the cell's nets, is held as the cell's own is, named by the
        subcell's path, as is the ring that it surrounds."""
        for net, found in (("mid", True), ("vdd", False)):
            with self.subTest(net):
                block, cell = _ringed(net)
                sub = Cell(cell.name)
                sub.add("m1", Rect(0, 0, 2000, 2000), "vdd")
                sub.guard_rings = list(cell.guard_rings)
                sub.subcell = True
                sub.freeze()
                top = Cell(cell.name)
                top.place("first", sub).transform = Transform(5000, 0, 180, False)
                subcells.flatten(top, block.module)
                top.freeze()
                rings = well_bias.ring_findings(top, block.package, RULES)
                if not found:
                    self.assertEqual(rings, [])
                    continue
                (ring,) = rings
                self.assertEqual(ring.item, "first/second")
                self.assertIn("on mid, no port", ring.context)
                self.assertIn("around ring 'first/guard'", ring.context)

    def test_a_child_s_second_ring_is_held_where_its_parent_joins_it(self) -> None:
        """The child's ring on its own supply port, which its parent joins
        to a signal, falls short as the parent's; joined to the parent's
        supply, it passes."""
        child, child_cell = _ringed("vdd")
        for joined, short in (("vdd", False), ("a", True)):
            with self.subTest(joined):
                netlist = Netlist()
                netlist.add("X1", child, vdd=joined, g="a", vss="vss")
                netlist.add(
                    "MP",
                    CORE.pmos(w=1000, l=CORE.min_length_nm),
                    d="a",
                    g="a",
                    s="vdd",
                    b="vdd",
                )
                parent = netlist.build(
                    "parent", [inp("a"), supply("vdd"), ground("vss")]
                )
                cell = Cell(parent.module.name)
                cell.place("X1", child_cell)
                found = well_bias.ring_findings(cell, parent.package, RULES)
                if short:
                    (finding,) = found
                    self.assertEqual(finding.item, "X1:second")
                    self.assertIn("on a, a SIGNAL port", finding.context)
                else:
                    self.assertEqual(found, [])


class ReportTest(unittest.TestCase):
    """The sign-off report that the action writes (`measuring.measure`), of the
    inverter of the sign-off tests' diagram
    (ledare/signoff/testdata/inverter.stk) drawn on gf180mcuD."""

    def setUp(self) -> None:
        self.block = _inverter()
        drawn = diagrams.of_block(self.block, "inverter.stk", GF180)
        self.cells = drawn.cell.library(GF180.name)

    def test_its_findings_follow_the_tap_distance_s(self) -> None:
        """With the supply's role changed in the circuit, which the cell
        doesn't see, the PMOS's n-well falls short, after the tap distance's
        finding and before the tap contacts' and the contact coverage's, in
        the catalogue's order."""
        package = circuit_pb2.Package()
        package.CopyFrom(self.block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        (vdd,) = [p for p in top.ports if p.name == "vdd"]
        vdd.role = circuit_pb2.Port.SIGNAL
        found = measuring.measure(self.cells, package, GF180)
        self.assertEqual(list(found.errors), [])
        self.assertEqual(
            [(f.hazard, f.item) for f in found.findings][1:2], [("well_bias", "MP")]
        )
        self.assertEqual(found.findings[0].hazard, "tap_distance")
        hazards = [f.hazard for f in found.findings]
        self.assertEqual(hazards[2:3], ["tap_contacts"])
        self.assertTrue(hazards[3:])
        # The inverter's sources at its rows' ends, which no tap butts.
        self.assertEqual(set(hazards[3:]), {"butted_taps", "contact_coverage"})
        self.assertNotIn("well_bias", [u.hazard for u in found.unchecked])
        self.assertEqual(
            list(found.checked),
            [
                "tap_distance",
                "well_bias",
                "tap_contacts",
                "butted_taps",
                "source_tap_distance",
                "guard_rings",
                "u_shaped_diffusion",
                "contact_coverage",
                "redundant_cuts",
                "matched_cuts",
                "device_sizes",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ],
        )

    def test_a_check_that_ran_is_checked_whatever_it_found(self) -> None:
        """The inverter's bodies are on its supply and ground: no finding
        of the well bias, but the check ran, on gf180mcuD; by sky130A's
        answer, unchecked, without Ledare's estimate of it, it didn't, nor,
        without Ledare's estimates, did the MOS capacitors' check; the
        speed-critical fanout's, which gf180mcuD answers by its own figure,
        did."""
        found = measuring.measure(self.cells, self.block.package, GF180)
        self.assertNotIn("well_bias", [f.hazard for f in found.findings])
        self.assertEqual(
            list(found.checked),
            [
                "tap_distance",
                "well_bias",
                "tap_contacts",
                "butted_taps",
                "source_tap_distance",
                "guard_rings",
                "u_shaped_diffusion",
                "contact_coverage",
                "redundant_cuts",
                "matched_cuts",
                "device_sizes",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ],
        )
        answers = signoff_pb2.Signoff()
        answers.CopyFrom(signoff_lib.load(GF180))
        answers.well_bias.CopyFrom(signoff_lib.load(SKY130).well_bias)
        found = measuring.measure(self.cells, self.block.package, GF180, answers)
        self.assertEqual(
            list(found.checked),
            [
                "tap_distance",
                "tap_contacts",
                "butted_taps",
                "source_tap_distance",
                "guard_rings",
                "u_shaped_diffusion",
                "redundant_cuts",
                "matched_cuts",
                "device_sizes",
                "speed_critical_fanout",
            ],
        )

    def test_spice_text_is_its_error(self) -> None:
        package = circuit_pb2.Package()
        package.CopyFrom(self.block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        top.external_spice.subckt = top.name
        found = measuring.measure(self.cells, package, GF180)
        self.assertIn("well_bias", [e.hazard for e in found.errors])
        self.assertNotIn("well_bias", [f.hazard for f in found.findings])
        self.assertNotIn("well_bias", found.checked)


class CircuitTest(unittest.TestCase):
    """The well bias of a sweep's report of the circuit alone
    (`measuring.measure_circuit`), which has no cell."""

    def setUp(self) -> None:
        self.package = circuit_pb2.Package()
        self.package.CopyFrom(_inverter().package)
        (top,) = [m for m in self.package.modules if m.name == self.package.top]
        top.external_spice.subckt = top.name

    def _answered(self, answer: signoff_pb2.WellBias) -> signoff_pb2.Signoff:
        answers = signoff_pb2.Signoff()
        answers.CopyFrom(signoff_lib.load(GF180))
        answers.well_bias.CopyFrom(answer)
        return answers

    def test_spice_text_is_its_error_where_it_runs(self) -> None:
        found = measuring.measure_circuit(self.package, GF180)
        self.assertIn("well_bias", [e.hazard for e in found.errors])
        self.assertNotIn("well_bias", found.checked)

    def test_an_answer_that_doesn_t_run_it_reads_no_spice_text(self) -> None:
        """Where the PDK answers the hazard unchecked or by its deck, the
        check of the circuit alone walks none of its modules, so a module of
        SPICE text is no error of it."""
        for answer in (
            signoff_pb2.WellBias(unchecked=pdk_pb2.Unchecked(reason="a test's")),
            signoff_pb2.WellBias(
                deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC)
            ),
        ):
            with self.subTest(answer=answer.WhichOneof("answer")):
                found = measuring.measure_circuit(
                    self.package, GF180, self._answered(answer)
                )
                self.assertNotIn("well_bias", [e.hazard for e in found.errors])
                self.assertNotIn("well_bias", [f.hazard for f in found.findings])
                self.assertNotIn("well_bias", found.checked)

    def test_a_cell_s_report_counts_its_bodies_whatever_the_answer(self) -> None:
        """The action's report, of a cell, counts the circuit's bodies
        whatever the PDK answers, so that a module of SPICE text is its
        error even where the answer doesn't run the check."""
        block = _inverter()
        cells = diagrams.of_block(block, "inverter.stk", GF180).cell.library(GF180.name)
        answer = signoff_pb2.WellBias(unchecked=pdk_pb2.Unchecked(reason="a test's"))
        found = measuring.measure(cells, self.package, GF180, self._answered(answer))
        self.assertIn("well_bias", [e.hazard for e in found.errors])


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of a
    report with the well
    bias's findings: it passes exactly where the target lists each, without
    `at_most`, as the rule states no figure; and of one where the check ran
    and found nothing, which it says."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self._report(_inverter(pmos=("tail", "tail")))
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

    def _report(self, block: Block) -> None:
        """Writes the report of the well bias's check of `block`."""
        found = report_pb2.SignoffReport(cell="tied", pdk=GF180.name)
        found.findings.extend(well_bias.findings(block.package, RULES, DIODES))
        found.checked.append("well_bias")
        self.report.write_bytes(found.SerializeToString())

    def _test(self, *known: str) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for entry in known:
            check, item, at_most, why = entry.split("|", 3)
            message = by_check.setdefault(
                check, exceptions_pb2.CheckExceptions(check=check)
            )
            added = message.items.add(name=item, why=why)
            if at_most:
                added.at_most = float(at_most)
        listed: list[str] = []
        with tempfile.TemporaryDirectory(dir=self.directory) as listed_dir:
            for check, message in by_check.items():
                path = Path(listed_dir) / f"{check}.binpb"
                path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{path}")
            printed = io.StringIO()
            with (
                mock.patch.dict(
                    os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
                ),
                contextlib.redirect_stdout(printed),
            ):
                code = answers_reading.main(
                    ["signoff", f"--report={self.report}", *listed]
                )
        return code, " ".join(printed.getvalue().split())

    def test_it_passes_where_the_device_is_listed(self) -> None:
        code, printed = self._test("well_bias|MP||a test's")
        self.assertEqual(code, 0, printed)
        self.assertIn("well_bias: MP: breaks the rule; its body, an n-well", printed)
        self.assertIn("known: a test's", printed)
        self.assertIn(
            "(GF180MCU design manual, 14.3.1 (LU.9 and LU.10), a guideline)", printed
        )

    def test_an_unlisted_one_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("which known_violations doesn't list on gf180mcuD", printed)

    def test_a_check_that_finds_nothing_says_so(self) -> None:
        self._report(_inverter())
        code, printed = self._test()
        self.assertEqual(code, 0, printed)
        self.assertIn(
            "well_bias: none falls short (GF180MCU design manual, 14.3.1 (LU.9 "
            "and LU.10), a guideline)",
            printed,
        )

    def test_an_entry_that_breaks_nothing_fails(self) -> None:
        code, printed = self._test("well_bias|MP||a test's", "well_bias|MN||misread")
        self.assertEqual(code, 1, printed)
        self.assertIn("known_violations lists well_bias's MN on gf180mcuD", printed)


if __name__ == "__main__":
    unittest.main()
